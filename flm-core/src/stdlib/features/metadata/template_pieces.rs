//! The pieces of the metadata: the setting `pieces` of the [`metadata`](super) feature, from
//! a name to an FLM text with placeholders that refer to the document's metadata
//! ([`PieceConfig`]). The title, the authors, the date and the abstract are the default
//! entries of this setting
//! ([`MetadataConfig::pieces`](super::MetadataConfig::pieces)).
//!
//! # The piece
//!
//! An entry `abstract` of the setting declares the piece `flm.metadata.abstract`
//! ([`piece_name`]). A name is made of ASCII letters, digits and hyphens; `read`,
//! `check-commands`, `parsed`, `show` and `value` are names of the feature itself and are
//! refused.
//! For each entry the feature declares:
//!
//! - the synthesized element `flm.metadata.<name>`, at the root of the piece's content;
//! - its general lowering rule ([`TemplatePieceRule`]), and its rule on the
//!   `latex-recomposed` backend, which writes the content back as LaTeX
//!   ([`TemplatePieceLatexRule`](super::latex::TemplatePieceLatexRule)); for the entry
//!   `title`, also its rule on the `text` backend
//!   ([`TitleTextRule`](super::TitleTextRule));
//! - the piece's table, of the same name, and the piece's declaration, a peer
//!   contribution to the service slot of the `pieces` feature ([`pieces::SLOT`]), placed
//!   and placed by default as the entry says;
//! - the stage that builds the piece, `flm.metadata.build-piece.<name>`
//!   ([`builder_name`]).
//!
//! # The template
//!
//! The content is written in the template language of user definitions
//! ([`template`](crate::lang::rewrites::userdefs::template)). A placeholder `#{path}`
//! refers to the value at that path of the metadata: the key, which is the name of the
//! reference, then each step below it, joined by `.`, an item of a list written by its
//! position from 0 (`#{author.0.name}`). The conditionals of the template language apply
//! (`\IfValueT{#{abstract}}{…}`), and so does its loop: in
//! `\Foreach{a}{#{author}}{#{a.name}}`, `#{a.name}` refers to the name of each author in
//! turn. The template is compiled once, when the registry is built; the build fails, naming
//! the entry, on a template that does not compile and on a placeholder whose path leads to
//! no node of the schema of a declared field ([`DeclaredFields`]). From a node, a key leads
//! to the schema of the property of that name or of `additionalProperties`, and a position
//! to the schema of `items`; the alternatives of a node (`anyOf`, `oneOf`, `allOf`) and the
//! definition its `$ref` names in the field's own `$defs` are nodes at the same path. These
//! are the keywords along which the marks of a field's schema are read, so that a
//! placeholder reaches every node whose marks the metadata is read with; a schema `true` is
//! a node, with no node below it.
//!
//! # Building the piece
//!
//! For a document, the builder instantiates the template with the values of the metadata, and
//! each placeholder is replaced by what is written for the value at its path. Nothing is
//! written for an absent value and for `null`. The declared field decides the form of any other
//! value:
//!
//! - Where the field's schema admits a list or a map at the path, the placeholder is replaced
//!   by a value node: a node of the element [`VALUE`] with no content, whose payload holds the
//!   path of the value ([`ValueRef`](super::ValueRef)). This holds for every value that the
//!   document writes there, a single text included. A command whose argument holds the
//!   placeholder (`\mycommand{#{catalog}}`) reads the node and builds content from the value
//!   ([`value_node`](super::value_node)). A value node that no command reads shows a text, a
//!   number or a truth value; a list or a map is reported as the Error
//!   [`UnsupportedValue`](super::UnsupportedValue) at the placeholder where the piece is
//!   lowered, and shows nothing.
//!   Where the placeholder stands alone as an entry of an argument that is a list, it is replaced
//!   by the entries that the value gives, not by a value node: `\ref{#{keywords}}` refers to each
//!   item of a list, and to a single text ([entries of a
//!   list](mod@crate::lang::rewrites::userdefs::instantiate#entries-of-a-list)).
//! - Elsewhere, a text at a node marked `markup` is written as the content nodes of its parsed
//!   tree, from the table of parsed texts ([`ParsedMetadata`]), and a plain text, a number or
//!   a truth value as its characters. Inside a formula of the piece, a plain text and a truth
//!   value are shown literally, as the argument of `\text` is. A text that could not be parsed, which the parse
//!   reports, is an absent value.
//!
//! A schema admits a list or a map at a path where one of the nodes at the path states the
//! type `array` or `object`, alone or in a list of types. Where no node at the path states
//! a type, the value of the document decides: a list or a map gives a value node, and any
//! other value is written as in the second case. For instance, `#{author}` is always a
//! value node, and `#{title}` and `#{author.0.name}` are content.
//!
//! A conditional on a placeholder (`\IfValueT{#{keywords}}{…}`) tests the value of the
//! metadata, not what is written for it
//! ([`ConditionalTest`](crate::lang::rewrites::userdefs::template::ConditionalTest)): for
//! instance, `\IfBooleanT{#{keywords}}{…}` writes its content for a list that has an item.
//!
//! A piece whose template names at least one value is placed only where one of these values
//! holds something to show: a text that could be parsed, a number or a truth value, itself or
//! inside a list or a map. A piece none of whose values does, such as one that names an absent
//! value or an empty list alone, holds no content and is not placed. A placeholder that refers
//! to the variable of a loop counts as the list of this loop: `#{a.name}` in
//! `\Foreach{a}{#{author}}{#{a.name}}` names the value `author`. The values alone decide
//! whether the piece is placed, not what a command or a loop shows of them: the piece
//! `\authorbylines{#{author}}` is placed, and is empty, for an author who has an
//! affiliation and whose name could not be parsed. A heading written in the template is a
//! heading inside a value: it is written without anchor, is in no table of contents and
//! may not be numbered. The placeholder of a block text stands where a block may stand;
//! where it stands in a place that takes inline content only (the argument of `\emph`),
//! the block is reported as any block written there is, at the piece. A command
//! `\metadata{path}` written in the template is an ordinary command of the piece's
//! content, reported where the piece is shown ([`show`](super::show)); only the
//! placeholders `#{path}` count for whether the piece is placed.

use std::fmt;
use std::sync::{Arc, OnceLock};

use techy::core::node::{NodeRef, NodeTree};
use techy::error::DiagnosticInfo as _;
use techy::latexlike::Mode;

use crate::core::data::store::StageOut;
use crate::core::data::table::TableHandle;
use crate::core::lowering::{DefaultMark, Lower, LowerCx, LowerError, Lowerer, Lowering, LoweringDecl, LoweringRule};
use crate::core::piece::{Piece, PieceDecl, PiecePlace};
use crate::core::plan::PlanCx;
use crate::core::registry::{BuildError, FeatureBuilder, Finalizer, LateInit, LateInitError};
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::copy::{copy_pieces_into_value, SynthesizedPiece, ValueContent, ValuePiece};
use crate::lang::mint::{ElementDef, SyntaxDef};
use crate::lang::rewrites::userdefs::{
    compile_template_with, instantiate, BadForeach, BadPlaceholder, CompiledTemplate, PlaceholderProblem,
    TemplateLanguage, TemplateSpec,
};
use crate::lang::{BuiltLang, Flm, FlmDiagnostic, FlmDiagnostics};
use crate::model::aspects::{BlockRole, BlockRoleAspect, FixedBlockRole};
use crate::model::element::ElementSpec;
use crate::model::names::{ElementName, Name, StageName};
use crate::stdlib::backends::{pieces, pres};

use super::build::{body, failed, spec};
use super::parse::{ParsedMetadata, PARSED};
use super::rules::{block, rule_name};
use super::show::{CHECK, SHOW};
use super::template_values::{vocabulary, MetadataBindings};
use super::value_node::VALUE;
use super::{DeclaredFields, FEATURE, READ, STYLE, TITLE};

/// The names of the feature itself that a piece of the setting may not take: a piece
/// `flm.metadata.<name>` would clash with the feature's capabilities [`READ`] and [`CHECK`],
/// its table [`PARSED`], the element of `\metadata`, [`SHOW`], and the element of a value
/// node, [`VALUE`]. (The element of `\authorbylines` has a name with a further dot, which no
/// entry gives.)
fn reserved() -> [&'static str; 5] {
    [READ, CHECK, PARSED.name(), SHOW, VALUE].map(|name| name.strip_prefix("flm.metadata.").unwrap_or(name))
}

/// Returns the name of the piece of the entry `name` of the setting `pieces`,
/// `flm.metadata.<name>`: also the name of its table and of the synthesized element at
/// the root of its content.
pub fn piece_name(name: &str) -> String {
    format!("flm.metadata.{name}")
}

/// Returns the path of the entry `name` in the settings of the feature, `pieces.<name>`,
/// as diagnostics name the piece.
pub(super) fn setting_path(name: &str) -> String {
    format!("pieces.{name}")
}

/// Returns the name of the stage that builds the piece of the entry `name` of the setting
/// `pieces`, `flm.metadata.build-piece.<name>`.
pub fn builder_name(name: &str) -> StageName {
    StageName::from(format!("flm.metadata.build-piece.{name}"))
}

/// One entry of the setting `pieces` of the `metadata` feature: a piece declared from a
/// template, `flm.metadata.<name>`.
///
/// # Examples
///
/// ```
/// use flm_core::core::piece::PiecePlace;
/// use flm_core::stdlib::features::metadata::PieceConfig;
///
/// let piece = PieceConfig::new(r"\paragraph*{Abstract.} #{abstract}").place(PiecePlace::AfterContent);
/// assert!(piece.default_on);
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PieceConfig {
    /// The content of the piece: an FLM text with placeholders in the language of a user
    /// definition's template, `#{path}` referring to the value at that path of the
    /// metadata (`\paragraph*{Abstract.} #{abstract}`).
    pub content: String,
    /// Where a backend places the piece: `before-content` (the default) or
    /// `after-content`.
    #[serde(default = "before_content")]
    pub place: PiecePlace,
    /// Whether every render places the piece unless its options leave it out; `true` by
    /// default.
    #[serde(default = "placed_by_default")]
    pub default_on: bool,
}

fn before_content() -> PiecePlace {
    PiecePlace::BeforeContent
}

fn placed_by_default() -> bool {
    true
}

impl PieceConfig {
    /// The piece of the content `content`, placed before the document's content and by
    /// default.
    pub fn new(content: impl Into<String>) -> PieceConfig {
        PieceConfig { content: content.into(), place: PiecePlace::BeforeContent, default_on: true }
    }

    /// Builder: sets where a backend places the piece.
    pub fn place(mut self, place: PiecePlace) -> PieceConfig {
        self.place = place;
        self
    }

    /// Builder: sets whether every render places the piece unless its options leave it
    /// out.
    pub fn default_on(mut self, on: bool) -> PieceConfig {
        self.default_on = on;
        self
    }

    /// The bytes the feature feeds into the registry digest for the entry.
    pub(super) fn digest_bytes(&self) -> Vec<u8> {
        // Taken apart by name, so a field added and not written here fails to compile.
        let PieceConfig { content, place, default_on } = self;
        let mut bytes = Vec::new();
        for part in [content.as_str(), place.as_str(), if *default_on { "on" } else { "off" }] {
            bytes.extend_from_slice(part.as_bytes());
            bytes.push(0);
        }
        bytes
    }
}

/// One piece of the setting, shared between its declarations, the build hook that
/// compiles its template, and its builder.
pub(super) struct TemplatePiece {
    /// The entry's name.
    name: String,
    /// The template text.
    content: String,
    /// The template, which the build hook compiled.
    compiled: OnceLock<CompiledTemplate>,
}

impl fmt::Debug for TemplatePiece {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TemplatePiece").field("name", &self.name).finish_non_exhaustive()
    }
}

/// Makes the declarations of the piece of the entry `name` of the setting `pieces`, whose
/// configuration is `config`, on behalf of the feature that `b` registers (see the [module
/// documentation](self)), and returns the piece, whose template the build hook compiles.
///
/// # Errors
///
/// [`BuildError::Feature`] for a name that is not made of ASCII letters, digits and
/// hyphens, and for a name of the feature itself; the [`BuildError`] of a declaration.
pub(super) fn declare(
    b: &mut FeatureBuilder<'_>,
    name: &str,
    config: &PieceConfig,
) -> Result<Arc<TemplatePiece>, BuildError> {
    let invalid = |rule: &str| BuildError::Feature {
        feature: b.feature().clone(),
        detail: format!("Invalid entry ‘{name}’ of setting ‘pieces’ of feature ‘{FEATURE}’: {rule}"),
    };
    let well_formed = !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    if !well_formed {
        return Err(invalid("a name must be made of ASCII letters, digits and hyphens"));
    }
    let reserved = reserved();
    if reserved.contains(&name) {
        let (last, others) = reserved.split_last().unwrap_or((&"", &[]));
        let others = others.iter().map(|other| format!("‘{other}’")).collect::<Vec<_>>().join(", ");
        return Err(invalid(&format!("a name may not be one of the feature's own names, {others} and ‘{last}’")));
    }
    let owner = b.feature().clone();
    let element = piece_name(name);
    b.element_type_text(element.as_str(), format!("The piece `{element}`, which shows the metadata."))?;
    let role = Arc::new(FixedBlockRole(BlockRole::Block)) as Arc<dyn BlockRoleAspect>;
    let docs = format!("The piece `{element}`, declared by the entry `{name}` of the setting `pieces`.");
    b.element(
        ElementDef::new(
            owner,
            Vec::<&str>::new(),
            SyntaxDef::Synthesized,
            Arc::new(ElementSpec::new(element.as_str()).docs(docs.as_str()).with(role)),
        )
        .docs(format!("{docs} No document can write it: a stage builds it from the metadata.")),
    )?;
    b.lowering_rule(
        LoweringRule::new(
            rule_name(&element),
            element.as_str(),
            LoweringDecl::new().produces(pres::BLOCK).produces(pres::PAR),
            Arc::new(TemplatePieceRule { role: Name::from(element.as_str()) }),
            DefaultMark::Everywhere,
        )
        .docs(format!("`{element}` lowers to a `flm.pres.block` of role `{element}` holding the content as blocks")),
    )?;
    super::latex::register_content_rule(b, &element)?;
    if element == TITLE {
        super::text::register_title_rule(b)?;
    }
    b.table_named::<Piece>(
        element.as_str(),
        format!("The piece `{element}`, built from its template and the metadata: its content, or nothing to place."),
    )?;
    let piece = Arc::new(TemplatePiece {
        name: name.to_string(),
        content: config.content.clone(),
        compiled: OnceLock::new(),
    });
    b.stage(Arc::new(PieceBuilder { piece: Arc::clone(&piece) }))?;
    // The pieces feature owns the slot, and may be absent: the piece is then placed by
    // no backend.
    let place = match config.place {
        PiecePlace::BeforeContent => "before",
        PiecePlace::AfterContent => "after",
    };
    b.peer_slot(
        pieces::SLOT,
        Arc::new(
            PieceDecl::new(element.as_str(), config.place, format!("the piece `{name}` of the metadata, {place} the content"))
                .default_on(config.default_on),
        ),
    )?;
    Ok(piece)
}

/// The finalizer of the `metadata` feature for the pieces of its setting `pieces`: once
/// the service slots are assembled, it registers the build hook that compiles their
/// templates against the declared fields ([`CompilePieces`]).
pub(super) struct DeclarePieceTemplates {
    pub(super) pieces: Vec<Arc<TemplatePiece>>,
}

impl Finalizer for DeclarePieceTemplates {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let services = b.services().expect("a finalizer runs after the slots are assembled");
        let fields = DeclaredFields::from_services(services);
        b.late_init(Arc::new(CompilePieces { pieces: self.pieces.clone(), fields }))
    }
}

/// The build hook ([`LateInit`]) that compiles the template of every piece of the setting
/// `pieces` once the language is built. A template that does not compile, or whose
/// placeholder leads to no node of a declared field's schema, fails the registry build: it
/// is configuration, and a mistake in it is reported once rather than in every document.
struct CompilePieces {
    pieces: Vec<Arc<TemplatePiece>>,
    fields: DeclaredFields,
}

impl LateInit for CompilePieces {
    fn late_init(&self, lang: &BuiltLang, _diags: &mut FlmDiagnostics) -> Result<(), LateInitError> {
        let language = TemplateLanguage::new(lang).map_err(|errors| {
            LateInitError::new(format!(
                "Failed to build the template language of feature ‘{FEATURE}’: {}",
                errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
            ))
        })?;
        let vocabulary = vocabulary(&self.fields);
        for piece in &self.pieces {
            let setting = setting_path(&piece.name);
            let label = format!("content of {setting}");
            let spec = TemplateSpec {
                text: &piece.content,
                mode: Mode::Text,
                vocabulary: &vocabulary,
                offset: 0,
                definition: &setting,
                label: &label,
                origin_label: &label,
                user_definition: false,
            };
            let template = compile_template_with(&spec, lang, &language).map_err(|diagnostics| {
                // The message of a bad loop names the setting itself, as does the message of a
                // bad placeholder, except the one for missing braces. Every other problem is
                // placed in the setting by a bracketed context.
                let names_setting = |diagnostic: &FlmDiagnostic| match diagnostic.data().downcast_ref::<BadPlaceholder>() {
                    Some(bad) => !matches!(bad.reason, PlaceholderProblem::MissingBraces { .. }),
                    None => diagnostic.identifier() == BadForeach::IDENTIFIER,
                };
                let messages = diagnostics.iter().map(|diagnostic| {
                    if names_setting(diagnostic) {
                        diagnostic.message()
                    } else {
                        format!("{} [in setting ‘{setting}’ of feature ‘{FEATURE}’]", diagnostic.message())
                    }
                });
                LateInitError::new(messages.collect::<Vec<_>>().join("; "))
            })?;
            // One hook per registry, run once.
            let _ = piece.compiled.set(template);
        }
        Ok(())
    }
}

/// The stage that builds one piece of the setting `pieces`, `flm.metadata.build-piece.<name>`
/// ([`builder_name`]): a compute stage that runs once per document. It reads the table of
/// parsed texts [`PARSED`] and writes the piece's table (see the [module
/// documentation](self)).
struct PieceBuilder {
    piece: Arc<TemplatePiece>,
}

impl Stage for PieceBuilder {
    fn decl(&self) -> StageDecl {
        let name = &self.piece.name;
        let element = piece_name(name);
        StageDecl::new(builder_name(name), Effect::Compute, Scope::Document)
            .writes(TableHandle::<Piece>::new(element.as_str()))
            .docs(format!(
                "Builds the piece `{element}` from its template and the document's metadata, declared by the \
                 entry `{name}` of the setting `pieces`."
            ))
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(PARSED)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let element = piece_name(&self.piece.name);
        let content = match cx.get(PARSED) {
            Ok(Some(parsed)) => self.build(cx, parsed, &element, out),
            Ok(None) => None,
            Err(error) => {
                failed(out, &format!("the piece ‘{element}’"), error.to_string());
                None
            }
        };
        match out.table(&TableHandle::<Piece>::new(element.as_str())) {
            Ok(table) => *table = Piece { content },
            Err(error) => failed(out, &format!("the piece ‘{element}’"), error.to_string()),
        }
    }
}

impl PieceBuilder {
    /// Returns the piece's content for the metadata `parsed`: the template, instantiated
    /// with the values of the metadata ([`MetadataBindings`]), inside one node of the piece's
    /// element; `None` when the template names values and none holds something to show.
    fn build(
        &self,
        cx: &StageCx<'_>,
        parsed: &ParsedMetadata,
        element: &str,
        out: &mut StageOut<'_>,
    ) -> Option<Arc<NodeTree<Flm>>> {
        let what = format!("the piece ‘{element}’");
        let Some(template) = self.piece.compiled.get() else {
            failed(out, &what, String::from("its template was not compiled"));
            return None;
        };
        let registry = cx.registry();
        let guard = registry.lang().guard();
        let fields = DeclaredFields::of(registry).unwrap_or_default();
        let bindings = spec(registry, VALUE).and_then(|value_node| {
            MetadataBindings::new(&self.piece.name, template, parsed, fields, value_node, guard)
        });
        let bindings = match bindings {
            Ok(bindings) => bindings,
            Err(detail) => {
                failed(out, &what, detail);
                return None;
            }
        };
        if !bindings.is_placed() {
            return None;
        }
        let built = instantiate(template.tree().root().span(), template, &bindings, guard, &mut out.diags)
            .map_err(|error| error.to_string())
            .and_then(|instance| {
                let root = instance.root();
                let spec = spec(registry, element)?;
                let nodes: Vec<NodeRef<'_, Flm>> = root.children().iter().collect();
                let node = SynthesizedPiece {
                    spec,
                    slot: pres::BODY_SLOT,
                    span: root.span().clone(),
                    state: Arc::clone(registry.lang().initial_state()),
                    body: body(&nodes),
                    payload: None,
                };
                copy_pieces_into_value(&[ValuePiece::Synthesized(&node)], &root, ValueContent::Own, guard)
                    .map_err(|error| error.to_string())
            });
        built.map_err(|detail| failed(out, &what, detail)).ok()
    }
}

/// The general lowering rule of the element of a piece of the setting `pieces`,
/// `flm.metadata.<name>.lower.default`, the default on every backend but
/// `latex-recomposed`, which has a rule of its own
/// ([`TemplatePieceLatexRule`](super::latex::TemplatePieceLatexRule)), and, for the title,
/// `text` ([`TitleTextRule`](super::TitleTextRule)). It requires the feature's style
/// [`STYLE`] and stages
///
/// ```text
/// flm.pres.block { role: flm.metadata.<name>, kinds: [metadata] }
///   └ the content, lowered as blocks: each paragraph a flm.pres.par
/// ```
///
/// A stylesheet or a LaTeX definition selects on the role.
#[derive(Debug)]
pub struct TemplatePieceRule {
    role: Name,
}

impl Lower for TemplatePieceRule {
    fn lower(&self, node: NodeRef<'_, Flm>, cx: &mut LowerCx<'_>, lw: &mut dyn Lowerer) -> Result<Lowering, LowerError> {
        lw.require(&Name::from(STYLE));
        let content: Vec<NodeRef<'_, Flm>> = node.children().iter().collect();
        let body = crate::stdlib::backends::lowering::lower_blocks_with_edges(cx, lw, &content, Vec::new(), Vec::new())?;
        let payload = block(self.role.as_str());
        Ok(Lowering::Emit(vec![lw.pres_with(cx, &ElementName::from(pres::BLOCK), payload, body)?]))
    }
}
