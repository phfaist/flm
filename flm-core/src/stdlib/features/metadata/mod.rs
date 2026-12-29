//! This module defines the `metadata` feature, which handles the document's metadata (its
//! title, its authors, its date, its abstract, and any other key the author writes about the
//! document): the fields declared for it, the parsing of its FLM texts, and the pieces that
//! show it before or after the document's content.
//!
//! # What an author writes, and what it produces
//!
//! The metadata is a map from a root key to its value. A *field* is a root key declared
//! with the JSON Schema of its value ([`fields`]): the configuration of the feature declares
//! fields ([`MetadataConfig::fields`]), by default `title`, `author`, `date` and `abstract`,
//! and any feature may declare one ([`declare_field`]). The value of a declared key is
//! checked against its schema when the metadata is read; the value of an undeclared key is
//! kept as written, unchecked.
//!
//! The title, the date, the abstract and each author's name, affiliations and notes are FLM
//! text, not plain text: a title may be `The \emph{Art} of \(x^2\)`. An author may have,
//! beside a name, affiliations, an email address (a plain text) and notes
//! ([`data`]). The author of the document does not write them with commands in
//! the document's text; the program that processes the document sets them. The `flm`
//! program reads them from the root keys `title`, `author`, `date` and `abstract` of a file's
//! front matter (the block of YAML at the top of the file). Each FLM text is parsed when the
//! document is processed, the abstract as blocks and the others as inline content, and a
//! problem in it is reported at its place in the file that holds it. The same holds for every
//! text of a declared field at a node marked `markup`, parsed under the layout its declaration
//! states ([`parse`]).
//!
//! A *piece* is a part of the output that a backend places before or after the
//! document's content (see [pieces](crate::guide::concepts_overview#pieces)). The
//! configuration of the feature declares the pieces that show the metadata
//! ([`MetadataConfig::pieces`]), each an FLM text with placeholders that refer to the values
//! of the metadata, such as `\paragraph*{Venue.} #{venue}` ([`template_pieces`]). Each piece
//! is a document-level synthesized value ([`Piece`](crate::core::piece::Piece)). By default,
//! there are four, in this order, each placed before the content by every render unless the
//! render options leave it out
//! ([`PieceDecl::default_on`](crate::core::piece::PieceDecl::default_on)):
//!
//! | Piece | Its content |
//! |---|---|
//! | [`TITLE`] (`flm.metadata.title`) | `#{title}` |
//! | [`AUTHOR`] (`flm.metadata.author`) | `\authorbylines{#{author}}` |
//! | [`DATE`] (`flm.metadata.date`) | `#{date}` |
//! | [`ABSTRACT`] (`flm.metadata.abstract`) | `#{abstract}` |
//!
//! On each output:
//!
//! - on the HTML and rendered-LaTeX outputs, each piece is a block of its own whose
//!   role is the piece's name and whose kind token is `metadata`
//!   ([`KIND_METADATA`]; a `<div>` on HTML). The title and the date hold one
//!   paragraph, and the abstract its blocks. The authors hold each author, one after the
//!   other, as a group of lines: the name, each affiliation, the email address (a link to
//!   `mailto:` and the address) and each note, each on a line of its own in a span whose role
//!   is the part's element name ([`rules`]). The HTML page also uses the words of the
//!   title piece as its `<title>`;
//! - on the plain-text output, each piece is such a block too, with two differences
//!   ([`text`]): the title is in bold, between two rule lines as wide as its widest
//!   printed line, and each part of an author after the name is indented by `1em`
//!   (two columns);
//! - on the recomposed LaTeX, each piece is its content written back as LaTeX, so that the
//!   title, the authors and the date are what a LaTeX document passes to `\title`,
//!   `\author` and `\date`: each author is the name, `\thanks{…}` for each note, then each
//!   affiliation and the email address after `\\`, the authors joined by `\and` ([`latex`]).
//!   That backend places a piece only where the render options of the `pieces` feature
//!   list it ([pieces in the recomposed
//!   LaTeX](crate::guide::rendering#pieces-in-the-recomposed-latex)).
//!
//! A piece none of whose values is present holds no content and is not placed, so a document
//! without metadata places nothing. A placeholder of a field that admits a list or a map gives
//! the command around it a node that refers to the value ([`value_node`]), except in an
//! argument that is itself a list, which takes the entries that the value gives
//! (`\ref{#{keywords}}`). The other keys of the metadata and of an author are data the library
//! shows only through a piece or the command `\metadata`; the program may pass them to the
//! tool it builds the final output with, such as a compose template ([`template_value`]).
//!
//! # Changing a field or a piece
//!
//! The default fields and pieces are entries of the settings `fields` and `pieces`, which a
//! source of settings changes as it changes any entry: another value replaces a field or the
//! fields of a piece, `false` removes the entry, and an entry of another name follows the
//! default ones. For instance, a document whose `author` has a form of its own declares the
//! field again and removes the piece, whose command `\authorbylines` reads the standard form
//! of the authors:
//!
//! ```yaml
//! author: {first: Ada, last: Lovelace}
//! flm:
//!   features:
//!     metadata:
//!       fields: {author: {type: object}}
//!       pieces: {author: false}
//! ```
//!
//! A piece whose placeholder refers to no declared field fails the registry build, so a field
//! is removed together with the pieces that show it.
//!
//! # The commands
//!
//! The command `\metadata{path}` shows the value at a path of the metadata where it is
//! written in the content, or in another text of the metadata: inline content, or the
//! blocks of a block text ([`show`]).
//!
//! The command `\authorbylines{#{author}}`, written in the content of a piece, shows the
//! authors at a value of the metadata, each author a group of lines ([`bylines`]). A document
//! cannot use it.
//!
//! # A piece built in code
//!
//! Another feature, or an extension, builds a piece of its own from the metadata: it
//! declares a field ([`declare_field`]), reads the table of parsed texts [`PARSED`] in a
//! stage of its own, composes the piece's content from the trees of the texts
//! ([`copy_pieces_into_value`](crate::lang::copy::copy_pieces_into_value)), and writes it
//! into the piece's table ([a metadata field, and a piece built from
//! it](crate::guide::extending#a-metadata-field-and-a-piece-built-from-it)).
//!
//! # What a program provides
//!
//! The metadata is an option value of the option type [`DocMeta`], bound per document:
//! an option type is a plain Rust struct a feature declares once, whose values are set
//! on a document or on a render request ([`crate::model::options`]). A program sets it
//! on the document it makes
//! ([`make_doc`](crate::core::assembly::make_doc)). It holds the
//! metadata as data (for example the root keys of a front matter), which the program
//! reads with [`DocMeta::read`]: the reading takes the declared fields of the registry
//! ([`DeclaredFields::of`]) and a checker of JSON Schemas
//! ([`SchemaChecker`](crate::core::schema::SchemaChecker)), and returns every problem
//! with its path ([`MetaDataError`]). The default fields have the same form for every program
//! ([`data`]): `title`, `date` and `abstract` one text each, `author` one author or a list of
//! authors, an author being a text (the name) or a map (`name`, `affiliation`, `email`,
//! `note`). Each text is kept as the author wrote it, with the
//! place it was written at ([`MetaText`], [`MetaPlace`]). See
//! [the document's metadata](crate::guide::embedding#the-documents-metadata) in the
//! embedding guide.
//!
//! # What the feature registers
//!
//! - the option type [`DocMeta`], bound per document;
//! - the service slot of the declared fields [`FIELDS_SLOT`] (`flm.metadata.fields`),
//!   the fields of its configuration, and a finalizer that refuses a key declared twice
//!   ([`fields`]);
//! - the stage [`PARSE`] (`flm.metadata.parse`, [`ParseMetadata`]), which parses every
//!   text of the metadata that a declared field marks as FLM and writes the table of
//!   parsed texts [`PARSED`] (`flm.metadata.parsed`, [`ParsedMetadata`]): from the path
//!   of each text to its tree, and the metadata as data. It provides the capability
//!   [`READ`] (`flm.metadata.read`), a member of the collection
//!   [`flm.validated`](crate::stdlib::VALIDATED) that every standard workflow
//!   demands, so that checking a document reports the problems the parse of its
//!   metadata finds. A problem found only when a piece is lowered for an output, such
//!   as a footnote in the title, is reported by a render only;
//! - for each entry of its setting `pieces`, a piece ([`template_pieces`]): its synthesized
//!   element, its lowering rules, its table, its piece declaration, contributed to the service
//!   slot of the `pieces` feature ([`pieces::SLOT`](crate::stdlib::backends::pieces::SLOT)),
//!   and the stage that builds it, `flm.metadata.build-piece.<name>`; the template is compiled
//!   once when the registry is built;
//! - the synthesized elements of one author ([`AUTHOR_ENTRY`], `flm.metadata.author.entry`)
//!   and of its parts ([`AUTHOR_NAME`], [`AUTHOR_AFFILIATION`], [`AUTHOR_EMAIL`],
//!   [`AUTHOR_NOTE`]); no document can write them. Their default lowering rules are in
//!   [`rules`], their rules on the recomposed LaTeX in [`latex`], and the rule of one author
//!   on the plain text in [`text`];
//! - the synthesized element [`VALUE`] (`flm.metadata.value`) of a value node, which stands
//!   at a placeholder of a field that admits a list or a map, and its lowering rule
//!   ([`value_node`]);
//! - the command `\metadata{path}`, its element [`SHOW`] (`flm.metadata.show`), the
//!   synthesized element [`SHOW_BLOCKS`] around the blocks it shows, their lowering rules,
//!   and the stage [`CHECK`] (`flm.metadata.check-commands`, [`CheckCommands`]), which
//!   reports a command that shows nothing; it provides the capability of the same name, a
//!   member of `flm.validated` ([`show`]);
//! - the command `\authorbylines`, its element [`BYLINES`] (`flm.metadata.author.bylines`)
//!   and its lowering rules ([`bylines`]);
//! - the diagnostic `flm.metadata.failed` ([`MetadataFailed`]), for a part of the
//!   metadata that could not be parsed or built; `flm.metadata.unsupported-value`
//!   ([`UnsupportedValue`]), for a list or a map at a placeholder of a piece that no command
//!   reads, or at `\metadata`; `flm.metadata.missing-value`
//!   ([`MissingValue`]), for `\metadata` at a path that holds no value;
//!   `flm.metadata.cyclic-text` ([`CyclicText`]), for a text that shows itself through
//!   `\metadata`; and `flm.metadata.invalid-bylines-argument`
//!   ([`InvalidBylinesArgument`]) and `flm.metadata.invalid-authors` ([`InvalidAuthors`]),
//!   for `\authorbylines` with an argument that refers to no value, or to a value of
//!   another form than the authors'.
//!
//! # Interactions with other features
//!
//! - `pieces` ([`pieces`](crate::stdlib::backends::pieces)): the feature contributes its
//!   piece declarations to that feature's service slot as peer contributions (values for a
//!   service slot another feature declares; see [services and service
//!   slots](crate::guide::concepts_overview#services-and-service-slots)); without the
//!   `pieces` feature no backend places the metadata.
//! - The LaTeX family ([`latex`](crate::stdlib::backends::latex)): the rules on the
//!   recomposed LaTeX are registered with peer declarations of the backend and of the
//!   macro construct, so that a registry without the LaTeX features still builds, with
//!   those rules set aside (excluded from rule selection; see
//!   [`PeerName`](crate::core::registry::PeerName)).
//! - `text` ([`text`](crate::stdlib::backends::text)): the rules on the plain text are
//!   registered with peer declarations of the backend and of the construct element
//!   `flm.pres.text.ruled`, in the same way.
//! - `check` ([`CheckWorkflow`](crate::stdlib::CheckWorkflow)): the capabilities
//!   [`READ`] and [`CHECK`] join the collection `flm.validated`.
//! - `blocks` ([`blocks`](crate::stdlib::features::blocks)): the block-structure pass asks
//!   the element of `\metadata` whether it is a block, which the declared fields decide.
//!
//! # Items
//!
//! - The feature: [`Metadata`], [`MetadataConfig`] ([`NamedField`], [`NamedPiece`]),
//!   [`feature`], [`FEATURE`].
//! - The pieces: [`template_pieces`], [`PieceConfig`], [`TemplatePieceRule`],
//!   [`UnsupportedValue`], [`TITLE`], [`AUTHOR`], [`DATE`], [`ABSTRACT`], [`KIND_METADATA`].
//! - The value node of a placeholder in a piece: [`value_node`], [`VALUE`],
//!   [`ValueRef`], [`ValueRule`].
//! - The command `\metadata{path}`: [`show`], [`SHOW`], [`SHOW_BLOCKS`], [`ShowRule`],
//!   [`ShowBlocksRule`], [`CHECK`], [`CheckCommands`], [`MissingValue`], [`CyclicText`].
//! - The command `\authorbylines`: [`bylines`], [`BYLINES`], [`BylinesRule`],
//!   [`InvalidBylinesArgument`], [`InvalidAuthors`].
//! - The declared fields: [`fields`], [`FieldDecl`], [`declare_field`],
//!   [`DeclaredFields`], [`FIELDS_SLOT`].
//! - The metadata: [`DocMeta`], [`MetaText`], [`MetaPlace`], [`template_value`]; written
//!   as data: [`data`], [`DocMeta::read`], [`TITLE_KEY`], [`AUTHOR_KEY`], [`DATE_KEY`],
//!   [`ABSTRACT_KEY`], [`NAME_KEY`], [`AFFILIATION_KEY`], [`EMAIL_KEY`], [`NOTE_KEY`],
//!   [`MetaPath`] (its steps are [`ValueStep`]s), [`MetaDataError`].
//! - The elements of an author: [`AUTHOR_ENTRY`], [`AUTHOR_NAME`], [`AUTHOR_AFFILIATION`],
//!   [`AUTHOR_EMAIL`], [`AUTHOR_NOTE`]; the payloads [`AffiliationPayload`] and
//!   [`EmailPayload`].
//! - The stages: [`PARSE`], [`READ`], [`ParseMetadata`], the table [`PARSED`]
//!   ([`ParsedMetadata`], [`ParsedText`]); [`MetadataFailed`].
//! - The lowering rules: [`rules`] ([`EntryRule`], [`PartRule`], [`EmailRule`]), [`latex`] and
//!   [`text`] ([`TitleTextRule`], [`EntryTextRule`]).
//! - The style identifier [`STYLE`] ([`stylesheet`]), which the rules of a piece
//!   require at every piece they stage, and the `latex-rendered` definition
//!   piece delivering it, [`latex_rendered`].

pub mod build;
pub mod bylines;
pub mod data;
pub mod fields;
pub mod latex;
pub mod latex_rendered;
mod own;
pub mod parse;
pub mod rules;
pub mod show;
pub mod template_pieces;
mod template_values;
pub mod text;
pub mod value_node;

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde_json::{Map, Value};
use techy::core::node::NodeRef;
use techy::serialize::SerialValue;

use crate::core::registry::{
    BuildError, CapabilityDef, DefContent, FeatureBuilder, FeatureInfo, FlmFeature, StyleDef,
};
use crate::core::schema::ValueStep;
use crate::core::services::Arity;
use crate::core::settings::{named, Entries, SettingsDecl};
use crate::lang::rewrites::userdefs::position_of;
use crate::lang::{Flm, PresPayload};
use crate::model::names::Name;
use crate::model::options::Bind;
use crate::stdlib::VALIDATED;

pub use build::MetadataFailed;
pub use bylines::{BylinesRule, InvalidAuthors, InvalidBylinesArgument, BYLINES};
pub use data::{
    ABSTRACT_KEY, AFFILIATION_KEY, AUTHOR_KEY, DATE_KEY, EMAIL_KEY, MetaDataError, MetaPath, NAME_KEY, NOTE_KEY,
    TITLE_KEY,
};
pub use fields::{declare_field, DeclaredFields, FieldDecl, MetadataConfig, NamedField, NamedPiece, FIELDS_SLOT};
pub use own::template_value;
pub use parse::{CyclicText, ParseMetadata, ParsedMetadata, ParsedText, UnsupportedValue, PARSED};
pub use rules::{EmailRule, EntryRule, PartRule};
pub use show::{CheckCommands, MissingValue, ShowBlocksRule, ShowRule, CHECK, SHOW, SHOW_BLOCKS};
pub use template_pieces::{PieceConfig, TemplatePieceRule};
pub use text::{EntryTextRule, TitleTextRule};
pub use value_node::{ValueRef, ValueRule, VALUE};

/// The feature's registered name, `metadata`.
pub const FEATURE: &str = "metadata";

/// The name of the title piece, `flm.metadata.title`, which the default entry `title` of the
/// setting `pieces` declares. It is also the name of the piece's table and of the synthesized
/// element at the root of the piece's content.
pub const TITLE: &str = "flm.metadata.title";

/// The name of the authors piece, `flm.metadata.author`, which the default entry `author` of
/// the setting `pieces` declares; see [`TITLE`].
pub const AUTHOR: &str = "flm.metadata.author";

/// The name of the synthesized element of one author among those that `\authorbylines`
/// shows, `flm.metadata.author.entry`. It holds the author's parts, in this order: one
/// [`AUTHOR_NAME`] node, one [`AUTHOR_AFFILIATION`] node per affiliation, one
/// [`AUTHOR_EMAIL`] node when the author has an email address, and one [`AUTHOR_NOTE`] node
/// per note.
pub const AUTHOR_ENTRY: &str = "flm.metadata.author.entry";

/// The name of the synthesized element of an author's name,
/// `flm.metadata.author.name`: it holds the name as inline content.
pub const AUTHOR_NAME: &str = "flm.metadata.author.name";

/// The name of the synthesized element of one affiliation of an author,
/// `flm.metadata.author.affiliation`: it holds the affiliation as inline content,
/// and carries the affiliation's number ([`AffiliationPayload`]).
pub const AUTHOR_AFFILIATION: &str = "flm.metadata.author.affiliation";

/// The name of the synthesized element of an author's email address,
/// `flm.metadata.author.email`: it holds no content, and carries the address
/// ([`EmailPayload`]).
pub const AUTHOR_EMAIL: &str = "flm.metadata.author.email";

/// The name of the synthesized element of one note about an author,
/// `flm.metadata.author.note`: it holds the note as inline content.
pub const AUTHOR_NOTE: &str = "flm.metadata.author.note";

/// The name of the date piece, `flm.metadata.date`, which the default entry `date` of the
/// setting `pieces` declares; see [`TITLE`].
pub const DATE: &str = "flm.metadata.date";

/// The name of the abstract piece, `flm.metadata.abstract`, which the default entry
/// `abstract` of the setting `pieces` declares; see [`TITLE`].
pub const ABSTRACT: &str = "flm.metadata.abstract";

/// The name of the stage that parses the texts of the metadata marked as FLM,
/// `flm.metadata.parse` ([`ParseMetadata`]). It writes the table [`PARSED`].
pub const PARSE: &str = "flm.metadata.parse";

/// The name of the capability `flm.metadata.read`: the document's metadata has
/// been parsed, and every problem the parse found has been reported. It is a member
/// of the collection [`flm.validated`](crate::stdlib::VALIDATED), so every
/// standard workflow runs the stage [`PARSE`].
pub const READ: &str = "flm.metadata.read";

/// The kind token that the blocks staged by the rules of the pieces carry,
/// `metadata`: a stylesheet or a program's lowering rule can select on it (see
/// [`pres::payload`](crate::stdlib::backends::pres::payload)).
pub const KIND_METADATA: &str = "metadata";

/// The feature's style identifier, `flm.metadata.style`, which the rules of a piece
/// ([`TemplatePieceRule`], [`TitleTextRule`]) require at every piece they stage, and the rule
/// of `\authorbylines` ([`BylinesRule`]) where it is applied. On
/// the `html` backend it names the feature's stylesheet ([`stylesheet`]);
/// on the `latex-rendered` backend
/// the feature's definition piece ([`latex_rendered::piece`]) delivers it.
pub const STYLE: &str = "flm.metadata.style";

/// The style definition [`STYLE`] on the `html` backend: one cascade layer that
/// sets the title large and bold, and the authors and the date indented under the
/// title, the authors one below the other, an author's affiliations, email
/// address and notes smaller than the name; the sizes, the indentation and the
/// spaces are custom properties it declares (`--flm-metadata-title-size`,
/// `--flm-metadata-line-indent`, `--flm-metadata-author-detail-size`, …). It
/// selects on the blocks and spans the general rules stage (their role and the
/// kind token [`KIND_METADATA`]), so it applies whatever compose template places
/// the pieces. It sets no rule between the pieces and the content: that belongs to
/// the page that places them.
pub fn stylesheet() -> StyleDef {
    StyleDef {
        id: Name::from(STYLE),
        content: vec![DefContent::Inline(String::from(include_str!("css/metadata.css")))],
        docs: String::from(
            "the document's title large and bold, and the authors and the date indented under the title, \
             each author's affiliations, email address and notes smaller than the name",
        ),
    }
}

/// The payload of an [`AUTHOR_AFFILIATION`] node: the affiliation's number.
///
/// The command `\authorbylines` numbers the distinct affiliations of the authors it shows from
/// 1, in the order in which they first appear. Two affiliations whose texts are the
/// same once the whitespace at both ends is trimmed are the same affiliation,
/// and carry the same number. No rule of this feature writes the number: it is
/// there for a lowering rule that marks each author with the numbers of the
/// author's affiliations and lists the affiliations once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AffiliationPayload {
    /// The number, counted from 1.
    pub number: usize,
}

impl PresPayload for AffiliationPayload {
    /// `{number}`.
    fn project(&self) -> SerialValue {
        SerialValue::Map(vec![(String::from("number"), SerialValue::Int(self.number as i64))])
    }
}

impl AffiliationPayload {
    /// The payload of the affiliation node `node`, or `None` for a node that
    /// carries none.
    pub fn of<'n>(node: &'n NodeRef<'_, Flm>) -> Option<&'n AffiliationPayload> {
        node.ext().payload.as_deref()?.downcast_ref::<AffiliationPayload>()
    }
}

/// The payload of an [`AUTHOR_EMAIL`] node: the address, as the author wrote it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailPayload {
    /// The address: `ada@example.com`.
    pub address: String,
}

impl PresPayload for EmailPayload {
    /// `{address}`.
    fn project(&self) -> SerialValue {
        SerialValue::Map(vec![(String::from("address"), SerialValue::Str(self.address.clone()))])
    }
}

impl EmailPayload {
    /// The payload of the email node `node`, or `None` for a node that carries
    /// none.
    pub fn of<'n>(node: &'n NodeRef<'_, Flm>) -> Option<&'n EmailPayload> {
        node.ext().payload.as_deref()?.downcast_ref::<EmailPayload>()
    }
}

/// A text of the metadata as the author wrote it, and where it was written
/// ([`DocMeta::text_at`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MetaText {
    /// The text: `The \emph{Art} of \(x^2\)`; a number or a truth value as the text it is
    /// written as.
    pub text: String,
    /// Where the text begins, when it was read from a file. A problem in the
    /// text is then reported at its line and column in that file.
    pub place: Option<MetaPlace>,
}

/// Where a text of the metadata begins: the file, the line and the column, the
/// line and the column counted from 1.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MetaPlace {
    /// The name of the file, as a diagnostic's position shows it.
    pub file: String,
    /// The line, counted from 1 at the top of the file.
    pub line: u32,
    /// The column, counted from 1 at the start of the line, in bytes.
    pub column: u32,
}

impl MetaPlace {
    /// Returns the place at `line` and `column` of the file named `file`.
    pub fn new(file: impl Into<String>, line: u32, column: u32) -> MetaPlace {
        MetaPlace { file: file.into(), line, column }
    }
}

/// The document's metadata: the option type the `metadata` feature declares, bound
/// per document (see the [module documentation](self)). It holds the metadata as data,
/// the map from each key to its value as written, and the place of each text where the
/// program knew it.
///
/// [`DocMeta::read`] makes it from data, checked against the declared fields; it is the
/// only way to make a `DocMeta` that holds something. The default holds nothing, and a
/// document whose metadata holds nothing places none of the default pieces.
///
/// # Examples
///
/// ```
/// use flm_core::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem};
/// use flm_core::model::options::OptionValues;
/// use flm_core::stdlib::features::metadata::{DeclaredFields, DocMeta};
/// use serde_json::{json, Value};
///
/// struct AcceptAll;
/// impl SchemaChecker for AcceptAll {
///     fn check(&self, _: &Value, _: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
///         Ok(Vec::new())
///     }
/// }
///
/// let data = json!({
///     "title": "On \\emph{flexible} markup",
///     "author": [{"name": "Ada", "affiliation": "University of X"}, "Grace"],
/// });
/// let fields = DeclaredFields::defaults();
/// let meta = DocMeta::read(&fields, data.as_object().unwrap(), |_| None, &AcceptAll).unwrap();
/// // The option values that a program sets on the document it makes with
/// // `make_doc(content, options, &registry)`.
/// let options = OptionValues::new().with(meta);
/// # let _ = options;
/// ```
#[derive(Debug, Clone, Default)]
pub struct DocMeta {
    data: Map<String, Value>,
    places: BTreeMap<MetaPath, MetaPlace>,
}

impl DocMeta {
    /// The metadata as data: the map from each key to its value, as written, in the order
    /// written.
    pub fn data(&self) -> &Map<String, Value> {
        &self.data
    }

    /// The value at `path`, if the metadata holds one there.
    pub fn value_at(&self, path: &MetaPath) -> Option<&Value> {
        let value = self.data.get(&path.key)?;
        path.steps.iter().try_fold(value, |value, step| match (step, value) {
            (ValueStep::Index(index), Value::Array(items)) => items.get(*index),
            (ValueStep::Key(key), Value::Object(entries)) => entries.get(key),
            _ => None,
        })
    }

    /// The path and the value that `written`, a path as an author writes it (in a
    /// placeholder, in `\metadata{…}`), designates: the key, then the steps below it, all
    /// joined by `.`, each step the key of a map or the position of an item of a list,
    /// counted from 0 ([`position_of`]), as the value there is a map or a list. `None` where the metadata
    /// holds no value there.
    ///
    /// # Examples
    ///
    /// ```
    /// # use flm_core::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem};
    /// # use flm_core::stdlib::features::metadata::{DeclaredFields, DocMeta};
    /// # use serde_json::{json, Value};
    /// # struct AcceptAll;
    /// # impl SchemaChecker for AcceptAll {
    /// #     fn check(&self, _: &Value, _: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
    /// #         Ok(Vec::new())
    /// #     }
    /// # }
    /// let data = json!({ "author": [{ "name": "Ada" }, "Grace"] });
    /// let fields = DeclaredFields::defaults();
    /// let meta = DocMeta::read(&fields, data.as_object().unwrap(), |_| None, &AcceptAll).unwrap();
    /// let (path, value) = meta.lookup("author.0.name").unwrap();
    /// assert_eq!((path.to_string(), value), ("author.0.name".to_string(), &json!("Ada")));
    /// assert!(meta.lookup("author.2").is_none());
    /// ```
    pub fn lookup(&self, written: &str) -> Option<(MetaPath, &Value)> {
        let mut segments = written.split('.');
        let key = segments.next()?;
        let mut path = MetaPath::of(key);
        let mut value = self.data.get(key)?;
        for segment in segments {
            let (step, next) = match value {
                Value::Object(entries) => (ValueStep::Key(segment.to_string()), entries.get(segment)?),
                Value::Array(items) => {
                    let index = position_of(segment)?;
                    (ValueStep::Index(index), items.get(index)?)
                }
                _ => return None,
            };
            path = path.then(step);
            value = next;
        }
        Some((path, value))
    }

    /// Where the text, the number or the truth value at `path` is written, when the
    /// program that read the metadata knew it.
    pub fn place_at(&self, path: &MetaPath) -> Option<&MetaPlace> {
        self.places.get(path)
    }

    /// The value at `path` read as a text, with its place: a text, or a number or a truth
    /// value read as the text it is written as; `None` for a value of another type, and
    /// where the metadata holds no value.
    pub fn text_at(&self, path: &MetaPath) -> Option<MetaText> {
        let text = match self.value_at(path)? {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(value) => value.to_string(),
            _ => return None,
        };
        Some(MetaText { text, place: self.place_at(path).cloned() })
    }

    /// Returns whether the metadata holds nothing.
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }
}

// A data value has no hash of its own; its written form stands for it, one
// written form per value. Two metadata are equal when they have the same keys in the
// same order, each with the same written form, and the same places, so that equal
// metadata hash alike.
impl PartialEq for DocMeta {
    fn eq(&self, other: &DocMeta) -> bool {
        self.places == other.places
            && self.data.len() == other.data.len()
            && self.data.iter().zip(&other.data).all(|((a, x), (b, y))| a == b && written(x) == written(y))
    }
}

/// The written form of `value`, its JSON text with the keys of each map in their order:
/// `Value`'s own equality ignores that order.
fn written(value: &Value) -> String {
    value.to_string()
}

impl Hash for DocMeta {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.data.len().hash(state);
        for (key, value) in &self.data {
            key.hash(state);
            written(value).hash(state);
        }
        self.places.hash(state);
    }
}

/// The `metadata` feature: the option type [`DocMeta`], the service slot of the declared
/// fields [`FIELDS_SLOT`], the stage [`PARSE`] and its table [`PARSED`], the pieces of its
/// configuration, and the commands `\metadata` and `\authorbylines` (see the [module
/// documentation](self)).
///
/// The feature is constructed from its configuration, [`MetadataConfig`]: the fields and
/// the pieces it declares. Registering the feature fails with
/// [`BuildError::Feature`] when a field of the configuration cannot be declared
/// ([`declare_field`]), and when the name of a piece is refused
/// ([`template_pieces`]).
///
/// Use [`feature()`] to obtain it with the default configuration as a value a package
/// entry can list.
#[derive(Debug, Default, Clone)]
pub struct Metadata {
    config: MetadataConfig,
}

impl Metadata {
    /// The feature with the configuration `config`.
    pub fn new(config: MetadataConfig) -> Metadata {
        Metadata { config }
    }

    /// The configuration this feature was constructed with.
    pub fn config(&self) -> &MetadataConfig {
        &self.config
    }
}

/// The declaration of the feature's settings: the fields of [`MetadataConfig`] are its
/// settings keys, and each field of `fields` is one entry of that map, merged entry by
/// entry over the sources of settings; an entry whose value is `false` removes the field
/// that an earlier source declares. The pieces are merged entry by entry too, and each
/// piece field by field. The lowest source holds the entries of the default configuration.
/// See [`crate::core::settings`].
fn settings() -> SettingsDecl {
    SettingsDecl::new(FEATURE)
        .config::<MetadataConfig>(
            "The declared fields of the document's metadata: for each key, the JSON Schema of its \
            value, with marks (a text marked `markup` is FLM); and the pieces that show the \
            metadata, each an FLM text with placeholders `#{path}` referring to it. By default, \
            the title, the authors, the date and the abstract. Fixed when the registry is \
            built: it cannot vary per document or per render.",
        )
        .collection("fields", Entries::Whole, || {
            let fields = MetadataConfig::default().fields;
            Ok(Value::Object(fields.into_iter().map(|field| (field.key, field.schema)).collect()))
        })
        .collection("pieces", Entries::Records, || named::to_data(&MetadataConfig::default().pieces, "name"))
}

impl FlmFeature for Metadata {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(FEATURE, "Document metadata").docs(
            "The document's metadata (its title, its authors, its date and any other key) as \
             an option set per document, the fields declared for it, and the pieces that show \
             it: by default the title, the authors, the date and the abstract, before the content.",
        )
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(settings())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        b.options_with_docs::<DocMeta>(
            Bind::Document,
            "the document's metadata: each key with its value as written, checked against the \
             declared fields, and the place of each text",
        )?;
        b.service_slot::<FieldDecl>(
            FIELDS_SLOT,
            Arity::OrderedMany,
            "the declared fields of the metadata, in the order declared: by the features in \
             the order they registered, the `metadata` feature declaring those of its \
             configuration",
        )?;
        for NamedField { key, schema } in &self.config.fields {
            declare_field(b, key.as_str(), schema.clone())?;
        }
        b.finalizer(Arc::new(fields::CheckFields))?;
        b.digest_input(&self.config.digest_bytes())?;
        let author_elements = rules::declare(b)?;
        latex::register(b)?;
        text::register(b)?;
        b.style_def(stylesheet())?;
        latex_rendered::register(b)?;
        b.table(
            PARSED,
            "The texts of the document's metadata marked as FLM, parsed: from the path of each \
             text to its tree, and the metadata as data.",
        )?;
        b.capability(CapabilityDef::new(READ).docs(
            "The document's metadata has been parsed, and every problem the parse found has \
             been reported. A member of `flm.validated`.",
        ))?;
        // One stage parses every marked text, read from one value at one time; it
        // joins `flm.validated` so that checking a document reports a problem in
        // its title as rendering it does.
        b.stage(Arc::new(ParseMetadata))?;
        b.collection_member(VALIDATED, READ)?;
        let declared = (self.config.pieces.iter())
            .map(|NamedPiece { name, piece }| template_pieces::declare(b, name, piece))
            .collect::<Result<Vec<_>, _>>()?;
        if !declared.is_empty() {
            b.finalizer(Arc::new(template_pieces::DeclarePieceTemplates { pieces: declared }))?;
        }
        let show_parts = show::declare(b)?;
        value_node::declare(b, show_parts)?;
        bylines::declare(b, author_elements)?;
        Ok(())
    }
}

/// Returns the [`Metadata`] feature, ready to be listed in a package entry.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::metadata;
///
/// assert_eq!(metadata::feature().info().name.as_str(), metadata::FEATURE);
/// ```
pub fn feature() -> Arc<dyn FlmFeature> {
    Arc::new(Metadata::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::hash_map::DefaultHasher;

    use crate::core::schema::{InvalidSchema, SchemaChecker, SchemaProblem};

    struct AcceptAll;

    impl SchemaChecker for AcceptAll {
        fn check(&self, _: &Value, _: &Value) -> Result<Vec<SchemaProblem>, InvalidSchema> {
            Ok(Vec::new())
        }
    }

    fn read(data: Value) -> DocMeta {
        DocMeta::read(&DeclaredFields::defaults(), data.as_object().unwrap(), |_| None, &AcceptAll).unwrap()
    }

    fn digest(meta: &DocMeta) -> u64 {
        let mut hasher = DefaultHasher::new();
        meta.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn the_hash_follows_the_written_form_of_the_data() {
        let base = read(serde_json::json!({"title": "A"}));
        assert_eq!(digest(&base), digest(&base.clone()));
        assert_ne!(digest(&base), digest(&read(serde_json::json!({"title": "A", "author": "B"}))));
        assert_ne!(digest(&read(serde_json::json!({"n": 1}))), digest(&read(serde_json::json!({"n": 2}))));
    }

    #[test]
    fn the_default_holds_nothing() {
        assert!(DocMeta::default().is_empty());
        assert!(!read(serde_json::json!({"date": "today"})).is_empty());
    }
}
