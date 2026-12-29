//! The standard features of flm-core: the features and backends that make the library
//! a working FLM processor, and the function that adds them to a package.
//!
//! A *feature* ([`FlmFeature`]) is a Rust value that contributes a related bundle of
//! things to a registry (elements, stages, tables, lowering rules, backends, services,
//! settings) through the feature builder ([`FeatureBuilder`]), and a *package* is a
//! named bundle of features together with the packages it builds on
//! ([`PackageEntry`]). A program declares its own package and adds the standard
//! features to it with [`add_features`]. The standard features provide:
//!
//! - the commands and environments an author writes: inline formatting, literal
//!   characters, headings, mathematics, labels and references, verbatim content, lists,
//!   footnotes and the other xnotes, hyperlinks, defined terms, theorems, quotations,
//!   annotations, images, floats, tables of cells, citations, included files and user
//!   definitions;
//! - the stages that structure and check a document: block structure, the element
//!   index, the table of reference points, numbering, and the checks every workflow runs
//!   (see [Every workflow validates](#every-workflow-validates-the-collection-flmvalidated)
//!   below);
//! - the document's metadata (title, authors, date, abstract), shown before the content, and the
//!   table of contents;
//! - four output formats: plain text (`text`), HTML (`html`), rendered LaTeX
//!   (`latex-rendered`) and recomposed LaTeX (`latex-recomposed`), the last two built
//!   on `latex`, which every LaTeX backend shares, with the lowering stage, the
//!   presentation elements and the pieces (the parts of the output placed before or
//!   after the content, such as the title; [`crate::core::piece`]) they share
//!   ([`backends`]);
//! - the `check` workflow, which validates a document and writes no output.
//!
//! The standard features process no mathematics: the `math` feature introduces
//! mathematics into the language, and another feature processes it, for example the
//! feature [`math-passthrough`](crate::math_passthrough), which carries every formula to
//! the output as written, or a feature of an extension that typesets formulas. A
//! registry that holds the standard features and no such feature builds and plans every
//! standard workflow, and a render reports each formula as an Error (the
//! [`math`](features::math) module documentation, *Processing mathematics*).
//!
//! The standard features have no special status: each registers through the same
//! feature builder a feature of another crate uses, so a program can add commands,
//! change how a standard element is rendered or add an output format without an
//! extension point made for the purpose (see [features and
//! packages](crate::guide::concepts_overview#features-and-packages), and [the extension
//! guide](crate::guide::extending) for writing a feature or a package).
//!
//! # Adding the standard features to a package
//!
//! A program written in Rust declares its package entry, adds the standard features to
//! it with [`add_features`] from a [`StdlibConfig`], and adds the entry to a registry
//! builder with
//! [`RegistryBuilder::use_package`](crate::core::registry::RegistryBuilder::use_package):
//!
//! ```
//! use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
//! use flm_core::stdlib::{self, StdlibConfig};
//!
//! let mut builder = RegistryBuilder::new();
//! builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
//! let registry = builder.build(&RegistryInputs::new())?;
//!
//! // The standard features ship the `check` workflow: validation, no output.
//! assert!(registry.workflow(stdlib::CHECK_WORKFLOW).is_some());
//! # Ok::<(), flm_core::core::registry::RegistryBuildError>(())
//! ```
//!
//! The package's name is the program's choice, and so are the features it adds to the
//! package after the standard ones.
//!
//! [`StdlibConfig`] holds the configuration of each of the eighteen standard features
//! that take one; the other fifteen take none. A feature's configuration is the plain
//! Rust value the feature is constructed from; it is fixed when the registry is built
//! and cannot vary per document or per render (see [settings, options and
//! configuration](crate::guide::concepts_overview#settings-options-and-configuration)).
//!
//! A program that reads its settings as data, for example from a document's front
//! matter, uses [`add_features_from_settings`] instead, in the build function of its
//! package's [`PackageFactory`](crate::core::registry::PackageFactory): the function
//! reads each feature's configuration from the settings it is given and leaves out the
//! features those settings switch off.
//!
//! The pipeline guide ([`crate::guide::pipeline`]) explains what a run does with the
//! stages the features declare, and the embedding guide ([`crate::guide::embedding`])
//! shows a complete program.
//!
//! # The standard features and where each is documented
//!
//! [`add_features`] adds the thirty-three features in this order, each once, after the
//! features the package entry holds. Each is given with the module that documents it:
//!
//! 1. `textstyles` ([`features::textstyles`]): `\emph`, `\textbf`, `\textit`, `\texttt`.
//! 2. `literals` ([`features::literals`]): the commands and characters that stand for
//!    one character of text, such as `\%` and `~`.
//! 3. `blocks` ([`features::blocks`]): paragraphs and blocks, typographic
//!    substitutions, and the check of the tree contract.
//! 4. `index` ([`features::index`]): the table of the nodes whose elements carry each
//!    aspect.
//! 5. `refpoints` ([`features::refpoints`]): the table of every reference point.
//! 6. `numbering` ([`features::numbering`]): counters, counter styles, and the number
//!    of every numbered reference point.
//! 7. `math` ([`features::math`]): inline and display mathematics: the display-math
//!    environments, their equation lines and numbers, the text commands of mathematics.
//! 8. `refs` ([`features::refs`]): `\label`, `\ref`, `\hyperref`, anchors, and the
//!    label check.
//! 9. `headings` ([`features::headings`]): `\section` to `\subparagraph`, and heading
//!    kinds a program declares.
//! 10. `verbatim` ([`features::verbatim`]): content taken exactly as written.
//! 11. `lists` ([`features::lists`]): `itemize`, `enumerate`, `description` and their
//!     `\item`s.
//! 12. `xnotes` ([`features::xnotes`]): `\footnote` and the other kinds of xnote.
//! 13. `href` ([`features::href`]): `\href`, `\url` and `\email`.
//! 14. `defterm` ([`features::defterm`]): the `defterm` environment and `\term`.
//! 15. `theorems` ([`features::theorems`]): `theorem`, `lemma`, `proof` and the other
//!     theorem kinds.
//! 16. `quote` ([`features::quote`]): `quote`, `blockquote` and `address`.
//! 17. `annotations` ([`features::annotations`]): a reviewer's highlights and
//!     comments, one command per configured reviewer.
//! 18. `graphics` ([`features::graphics`]): `\includegraphics`.
//! 19. `floats` ([`features::floats`]): `figure`, `table` and other float types, with
//!     their captions.
//! 20. `cells` ([`features::cells`]): tables of cells, the `cells` environment.
//! 21. `citations` ([`features::citations`]): `\cite` and the list of cited works.
//! 22. `input` ([`features::input`]): `\input`, the content of another file.
//! 23. `userdefs` ([`features::userdefs`]): macros and environments defined by
//!     substitution.
//! 24. `lowering` ([`backends::lowering`]): the lowering stage, and the lowering rules
//!     of the structural elements.
//! 25. `metadata` ([`features::metadata`]): the document's title, authors, date and abstract.
//! 26. `toc` ([`features::toc`]): the table of contents, a table of the listed
//!     headings and a piece placed before the content.
//! 27. `pieces` ([`backends::pieces`]): what a backend places before or after the
//!     document's content.
//! 28. `text` ([`backends::text`]): the plain-text backend and the `text` workflow.
//! 29. `latex` ([`backends::latex`]): what every LaTeX backend shares.
//! 30. `latex-recomposed` ([`backends::latex_recomposed`]): the recomposed-LaTeX
//!     backend and the `latex-recomposed` workflow.
//! 31. `latex-rendered` ([`backends::latex_rendered`]): the rendered-LaTeX
//!     backend and the `latex-rendered` workflow.
//! 32. `html` ([`backends::html`]): the HTML backend and the `html` workflow.
//! 33. `check` ([`CheckWorkflow`]): the collection `flm.validated` and the `check`
//!     workflow.
//!
//! The order is the order in which the registry registers them. It breaks the tie between two
//! stages a plan could run in either order, it decides which feature is recorded as
//! the owner of an element value two features both declare (the one placed last), and, where two
//! features define one command name in the same parsing mode, it decides whose
//! definition applies: the later one, and the clash is reported unless the feature
//! order places that feature explicitly after the other, or that feature declares an
//! override. A weak declaration of the name applies only where no feature declares the
//! name ordinarily in that mode, whatever the order (see [`crate::lang::mint::packages`]).
//!
//! # Every workflow validates: the collection `flm.validated`
//!
//! A *collection* is a name for a set of capabilities that any feature may add to:
//! demanding the collection demands every member, and a collection can be demanded but
//! never provided ([`CollectionDef`]).
//!
//! The `check` feature ([`CheckWorkflow`]) declares the collection [`VALIDATED`]
//! (`flm.validated`) and the workflow [`CHECK_WORKFLOW`] (`check`), which demands the
//! collection and nothing else: a run of `check` validates the document and writes no
//! output. The workflows of the four standard backends, `text`, `html`,
//! `latex-rendered` and `latex-recomposed`, demand the collection beside their output. A render therefore
//! reports the problems `check` reports: a label written twice or a cited key with no
//! entry is reported alike by a render and by `check`.
//!
//! The members the standard features add are:
//!
//! - `flm.blocks.contract-checked` ([`blocks`](features::blocks)): every tree
//!   satisfies the [tree contract](crate::lang::rewrites::blocks::check), or its
//!   violations are reported.
//! - `flm.refs.check-labels` ([`refs`]): no label is written twice,
//!   every label's type is one its construct accepts, and every reference that
//!   resolves to nothing is reported.
//! - `flm.theorems.check-proofs` ([`theorems`](features::theorems)): every statement
//!   that expects a proof and has none is reported, and so is every malformed
//!   back-reference of a proof.
//! - `flm.floats.check-handlers` ([`floats`](features::floats)): every content handler
//!   that a float type used in the document requires and no feature registers is
//!   reported.
//! - `flm.citations.check` ([`citations`](features::citations)): every cited key with
//!   no entry is reported.
//! - `flm.metadata.read` ([`metadata`](features::metadata)): the document's metadata is
//!   parsed, and the problems the parse finds are reported.
//! - `flm.input.spliced` ([`input`]): the content of every included
//!   file is in place in the document's trees.
//!
//! The feature that processes mathematics adds one more member, the check of the
//! formulas. Its check stage provides `flm.math.content`, which the
//! [`math`](features::math) feature declares (a stage has checked the content of every
//! formula), and which no standard feature provides or adds. The feature
//! [`math-passthrough`](crate::math_passthrough) adds `flm.math.content` itself; its
//! stage `flm.math-passthrough.check` accepts every formula and reports every equation
//! line that holds no mathematics. An extension adds to a collection
//! only a capability named under its own stem, so the `math-mathjax` extension adds
//! `math-mathjax.check`, which its check provides beside `flm.math.content`. Where two
//! such features are registered, the plan request prefers one stage, because a
//! capability with two providers and nothing to choose between them makes the plan
//! build fail ([`PlanError::Contested`](crate::core::plan::PlanError::Contested)).
//!
//! A feature adds its member from its own registration
//! ([`FeatureBuilder::collection_member`]), in any order of registration. In a
//! registry that does not hold the `check` feature, the build drops the member without
//! a diagnostic, so a feature that adds a check still registers on its own. A registry
//! that holds a standard backend feature but not the `check` feature fails to build,
//! because the backend's workflow demands the collection `flm.validated`, which no
//! feature then declares; a
//! program that wants the checks without the rest of the standard features registers
//! [`check_feature`] beside its own features.
//!
//! The checks read the document's trees as the plan's rewrites leave them. Where a
//! render of the recomposed LaTeX keeps the use sites of a user definition (to write
//! them back as calls), the checks see the call and not the definition's expansion;
//! LaTeX checks that content when it compiles the output.
//!
//! An Error a check reports does not stop a render. The stages of the standard
//! backends have no effect outside the run's store, so the run's error gate (see [the
//! error gate](crate::guide::embedding#the-error-gate)) does not stop them: the output
//! is computed, and the diagnostics are reported beside it.
//!
//! **An unresolved reference is the only problem whose severity depends on the
//! workflow.** The label check of the [`refs`] feature reads how the
//! references were resolved, so every plan that demands the collection runs the
//! resolution of references and reports the references that resolve to nothing. A plan
//! that renders nothing cannot know whether a label would resolve in a render, because
//! a render may install the external index of labels defined in other documents
//! ([`EXTERNAL_INDEX`](features::refs::EXTERNAL_INDEX)). An unresolved
//! reference is therefore a Warning under `check`, regardless of
//! [`RefsRenderOptions`](features::refs::RefsRenderOptions), and an Error under a
//! rendering workflow unless those options allow it. A label written twice and a label
//! of a type its construct does not accept are Errors under every workflow, because
//! each is a fact of the document alone.

pub mod backends;
pub mod features;
pub mod placing;

use std::sync::Arc;

use crate::core::registry::{
    BuildError, CollectionDef, FeatureBuilder, FeatureInfo, FlmFeature, PackageEntry, WorkflowDef,
};
use crate::core::settings::PackageSettings;
use crate::stdlib::backends::{html, latex, latex_recomposed, latex_rendered, lowering, pieces, text};
use crate::stdlib::features::annotations::{AnnotationsConfig, AnnotationsFeature};
use crate::stdlib::features::blocks::{Blocks, BlocksConfig};
use crate::stdlib::features::defterm::{Defterm, DeftermConfig};
use crate::stdlib::features::cells::{Cells, CellsConfig};
use crate::stdlib::features::citations::{Citations, CitationsConfig};
use crate::stdlib::features::floats::{Floats, FloatsConfig};
use crate::stdlib::features::graphics::{Graphics, GraphicsConfig};
use crate::stdlib::features::headings::{Headings, HeadingsConfig};
use crate::stdlib::features::lists::{Lists, ListsConfig};
use crate::stdlib::features::math::{Math, MathConfig};
use crate::stdlib::features::metadata::{Metadata, MetadataConfig};
use crate::stdlib::features::numbering::{Numbering, NumberingConfig};
use crate::stdlib::features::quote::{Quote, QuoteConfig};
use crate::stdlib::features::refs::RefsConfig;
use crate::stdlib::features::theorems::{Theorems, TheoremsConfig};
use crate::stdlib::features::toc::{Toc, TocConfig};
use crate::stdlib::features::userdefs::{Userdefs, UserdefsConfig};
use crate::stdlib::features::xnotes::{XnotesConfig, XnotesFeature};
use crate::stdlib::features::{
    href, index, input, literals, refpoints, refs, textstyles, verbatim,
};

/// The registered name of the [`CheckWorkflow`] feature, `check`. The feature
/// and the workflow it declares ([`CHECK_WORKFLOW`]) have the same name.
pub const CHECK_FEATURE: &str = "check";

/// The name of the collection `flm.validated`, which every check of the standard
/// features joins: demanding it demands every member, so a plan that demands it
/// runs every check the registry holds.
///
/// The [`CheckWorkflow`] feature declares the collection. Every workflow the
/// standard features register demands it: [`CHECK_WORKFLOW`] demands it alone, and the
/// workflows of the `text`, `html` and `latex-recomposed` backends demand it beside
/// their output, so a document gets the same diagnostics under every workflow
/// (with one exception, an unresolved reference). The [module
/// documentation](self#every-workflow-validates-the-collection-flmvalidated) lists
/// the members.
pub const VALIDATED: &str = "flm.validated";

/// The name of the `check` workflow, `check`: it demands [`VALIDATED`] and
/// nothing else, so a run of it validates the document and writes no output.
///
/// A rendering workflow runs the same checks, because it demands [`VALIDATED`]
/// beside its output. The only diagnostic whose severity differs is an
/// unresolved reference: a Warning under `check`, an Error under a rendering
/// workflow unless the render options of the `refs` feature allow it (see the
/// [module documentation](self#every-workflow-validates-the-collection-flmvalidated)).
pub const CHECK_WORKFLOW: &str = "check";

/// The configuration of the standard features: one field for each of the eighteen
/// standard features that take a configuration. The other fifteen features take
/// none.
///
/// [`add_features`] constructs each of these features from its field. Each field's
/// documentation says what it holds and what its default is; [`StdlibConfig::new`]
/// is the default of every field. A feature's configuration is the plain Rust
/// value the feature is constructed from; it is fixed when the registry is built
/// and cannot vary per document or per render (see [settings, options and
/// configuration](crate::guide::concepts_overview#settings-options-and-configuration)).
/// The configurations are fixed then because the commands the language knows, the
/// trees a run freezes and the reference points that are numbered depend on them.
///
/// A program that reads the configurations as data uses
/// [`add_features_from_settings`], which reads each field from the settings of
/// its feature.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::StdlibConfig;
/// use flm_core::stdlib::features::blocks::BlocksConfig;
/// use flm_core::stdlib::features::headings::HeadingsConfig;
///
/// let config = StdlibConfig::new()
///     .blocks(BlocksConfig::no_typography())
///     .headings(HeadingsConfig::new().run_in_levels([4, 5]));
/// assert!(!config.blocks.auto_unicode_quotes);
/// assert!(config.headings.heading("paragraph").is_some_and(|kind| kind.run_in));
/// ```
#[derive(Debug, Clone, Default)]
pub struct StdlibConfig {
    /// The `blocks` feature's text options.
    pub blocks: BlocksConfig,
    /// The `userdefs` feature's user definitions and expansion depth limit. A
    /// program that gathers definitions from several sources merges them into
    /// this one configuration.
    pub userdefs: UserdefsConfig,
    /// The `headings` feature's heading kinds and heading commands, and which
    /// kinds are numbered. By default, the five standard kinds `section` to
    /// `subparagraph` and the kind `backmatter`, which has no command, none set
    /// as a run-in heading and none numbered.
    pub headings: HeadingsConfig,
    /// The `numbering` feature's style replacements: counter styles that each
    /// replace, by name, the counter style a feature declared. No replacement by
    /// default.
    pub numbering: NumberingConfig,
    /// The `math` feature's configuration: whether equations are numbered. They
    /// are by default.
    pub math: MathConfig,
    /// The `refs` feature's configuration: the texts that join the items of a
    /// reference to several targets. By default, `A and B` and `A, B, and C`.
    pub refs: RefsConfig,
    /// The `lists` feature's list environments: whether each numbers its
    /// items, and the labels it writes beside them at each depth. By default,
    /// `itemize`, `enumerate` and `description`.
    pub lists: ListsConfig,
    /// The `xnotes` feature's xnote kinds: each kind's commands, words,
    /// numbering, placement and list. By default, the one kind `footnote`,
    /// written `\footnote{…}`, numbered and listed after the content.
    pub xnotes: XnotesConfig,
    /// The `defterm` feature's configuration: the lead-in a term definition
    /// opens with, a template in which `#{term}` is the term. By default,
    /// `#{term}: `.
    pub defterm: DeftermConfig,
    /// The `theorems` feature's theorem classes and theorem kinds: the
    /// theorem-like environments, their words, numbering, heading, closing mark
    /// and back-reference. By default, the eight standard kinds, `theorem` to
    /// `proof`.
    pub theorems: TheoremsConfig,
    /// The `quote` feature's quote environments: the quotation section commands
    /// each accepts, and what content written outside any quotation section is
    /// read as. By default, `quote`, `blockquote` and `address`.
    pub quote: QuoteConfig,
    /// The `annotations` feature's annotators: each one's command and
    /// initials, in order. By default, no annotator, and therefore no command.
    pub annotations: AnnotationsConfig,
    /// The `graphics` feature's configuration: whether `\includegraphics` can be
    /// written anywhere in the document's text, and not only in a float's body.
    /// Not by default.
    pub graphics: GraphicsConfig,
    /// The `floats` feature's float types: each one's numbering policy,
    /// words, content handlers and label types. By default, `figure` and
    /// `table`, each numbered when it carries a `\label`.
    pub floats: FloatsConfig,
    /// The `cells` feature's configuration: whether the `cells` environment can
    /// be written anywhere a block can, and not only in the body of a float of
    /// the `table` float type. Not by default.
    pub cells: CellsConfig,
    /// The `citations` feature's configuration: the form of a citation mark, the
    /// citation counter style and the text before a note. By default, bracketed marks:
    /// arabic numbers between `[` and `]`, the words `ref.~` and `refs.~`, and
    /// `; ` before a note.
    pub citations: CitationsConfig,
    /// The `metadata` feature's configuration: the declared fields of the metadata, and the
    /// pieces that show it. By default, `title`, `author`, `date` and `abstract`, and a piece
    /// for each.
    pub metadata: MetadataConfig,
    /// The `toc` feature's configuration: the heading of the table of
    /// contents. By default, the title `Contents`, of the heading kind
    /// `backmatter`, written above the entries.
    pub toc: TocConfig,
}

impl StdlibConfig {
    /// The default configuration: every family of typographic substitutions on,
    /// no user definitions, the five standard heading kinds and their commands
    /// and the heading kind `backmatter` with none numbered, no counter style
    /// replaced, equations numbered, the default texts that join a reference to
    /// several targets, the three standard list environments, the one xnote
    /// kind `footnote`, the lead-in `#{term}: `, the eight standard theorem
    /// kinds, the three standard quote environments, no annotator,
    /// `\includegraphics` only in a float's body, the float types `figure` and
    /// `table`, the `cells` environment only in the body of a `table` float,
    /// bracketed citation marks in the default citation counter style, the
    /// metadata fields `title`, `author`, `date` and `abstract`, each with its piece,
    /// and the title `Contents` above the entries of the table of contents.
    pub fn new() -> StdlibConfig {
        StdlibConfig::default()
    }

    /// Builder: sets the `blocks` feature's text options.
    pub fn blocks(mut self, blocks: BlocksConfig) -> StdlibConfig {
        self.blocks = blocks;
        self
    }

    /// Builder: sets the `userdefs` feature's user definitions and expansion
    /// depth limit.
    pub fn userdefs(mut self, userdefs: UserdefsConfig) -> StdlibConfig {
        self.userdefs = userdefs;
        self
    }

    /// Builder: sets the `headings` feature's heading kinds, heading commands, and
    /// which kinds are numbered.
    pub fn headings(mut self, headings: HeadingsConfig) -> StdlibConfig {
        self.headings = headings;
        self
    }

    /// Builder: sets the `numbering` feature's counter style replacements.
    pub fn numbering(mut self, numbering: NumberingConfig) -> StdlibConfig {
        self.numbering = numbering;
        self
    }

    /// Builder: sets the `math` feature's configuration.
    pub fn math(mut self, math: MathConfig) -> StdlibConfig {
        self.math = math;
        self
    }

    /// Builder: sets the `refs` feature's configuration.
    pub fn refs(mut self, refs: RefsConfig) -> StdlibConfig {
        self.refs = refs;
        self
    }

    /// Builder: sets the `lists` feature's list environments.
    pub fn lists(mut self, lists: ListsConfig) -> StdlibConfig {
        self.lists = lists;
        self
    }

    /// Builder: sets the `xnotes` feature's xnote kinds.
    pub fn xnotes(mut self, xnotes: XnotesConfig) -> StdlibConfig {
        self.xnotes = xnotes;
        self
    }

    /// Builder: sets the `defterm` feature's configuration.
    pub fn defterm(mut self, defterm: DeftermConfig) -> StdlibConfig {
        self.defterm = defterm;
        self
    }

    /// Builder: sets the `theorems` feature's theorem classes and theorem kinds.
    pub fn theorems(mut self, theorems: TheoremsConfig) -> StdlibConfig {
        self.theorems = theorems;
        self
    }

    /// Builder: sets the `quote` feature's quote environments.
    pub fn quote(mut self, quote: QuoteConfig) -> StdlibConfig {
        self.quote = quote;
        self
    }

    /// Builder: sets the `annotations` feature's annotators.
    pub fn annotations(mut self, annotations: AnnotationsConfig) -> StdlibConfig {
        self.annotations = annotations;
        self
    }

    /// Builder: sets the `graphics` feature's configuration.
    pub fn graphics(mut self, graphics: GraphicsConfig) -> StdlibConfig {
        self.graphics = graphics;
        self
    }

    /// Builder: sets the `floats` feature's float types.
    pub fn floats(mut self, floats: FloatsConfig) -> StdlibConfig {
        self.floats = floats;
        self
    }

    /// Builder: sets the `cells` feature's configuration.
    pub fn cells(mut self, cells: CellsConfig) -> StdlibConfig {
        self.cells = cells;
        self
    }

    /// Builder: sets the `citations` feature's configuration.
    pub fn citations(mut self, citations: CitationsConfig) -> StdlibConfig {
        self.citations = citations;
        self
    }

    /// Builder: sets the `metadata` feature's configuration.
    pub fn metadata(mut self, metadata: MetadataConfig) -> StdlibConfig {
        self.metadata = metadata;
        self
    }

    /// Builder: sets the `toc` feature's configuration.
    pub fn toc(mut self, toc: TocConfig) -> StdlibConfig {
        self.toc = toc;
        self
    }
}

/// Returns `entry` with the thirty-three standard features added after the
/// features it holds, each once, in the order the [module
/// documentation](self#the-standard-features-and-where-each-is-documented)
/// lists them, with the eighteen configurable features constructed from the
/// fields of `config`.
///
/// A program declares its package, adds the standard features to it, and adds
/// its own features after them; the module documentation has an example. A
/// program that reads its settings as data uses [`add_features_from_settings`]
/// instead.
pub fn add_features(mut entry: PackageEntry, config: StdlibConfig) -> PackageEntry {
    entry.features.extend(standard_features(config));
    entry
}

/// Returns `entry` with the standard features added after the features it
/// holds, in the order of [`add_features`], each configured from the settings,
/// and without the features the settings switch off.
///
/// The function reads the configuration of each of the eighteen configurable
/// features from its settings, and takes the default where the settings give
/// none. A program that chooses its packages by name and reads their settings
/// as data calls it in the build function of its package's
/// [`PackageFactory`](crate::core::registry::PackageFactory): the factory then
/// lists each standard feature with the declaration of its settings when it
/// takes some ([`FlmFeature::settings`]), and the program reads the settings
/// against those declarations. The features
/// the entry already holds are kept, whatever the settings say about them.
///
/// The settings also hold option values (values of a feature's option types).
/// The package entry does not take them: the program sets them on the document
/// and on the render request (see [`crate::core::settings::FeatureSettings`]).
/// A program written in Rust that builds its configuration in code calls
/// [`add_features`].
///
/// # Examples
///
/// ```
/// use flm_core::core::registry::{PackageEntry, PackageFactory, RegistryBuilder, RegistryInputs};
/// use flm_core::core::settings::PackageSettings;
/// use flm_core::stdlib;
///
/// let factory = PackageFactory::new("std", |settings: &PackageSettings| {
///     Ok(stdlib::add_features_from_settings(PackageEntry::new("std"), settings))
/// })?;
/// let math = factory.settings("math").expect("math takes settings");
/// let data = serde_json::json!({ "numbered_equations": false });
///
/// let mut settings = PackageSettings::new();
/// settings.insert(math.read(data.as_object().unwrap()).unwrap());
/// settings.switch_off("annotations");
///
/// let entry = factory.build(&settings)?;
/// assert!(entry.features.iter().all(|feature| feature.info().name != "annotations"));
/// let mut builder = RegistryBuilder::new();
/// builder.use_package(entry);
/// assert!(builder.build(&RegistryInputs::new()).is_ok());
/// # Ok::<(), flm_core::core::registry::PackageError>(())
/// ```
pub fn add_features_from_settings(mut entry: PackageEntry, settings: &PackageSettings) -> PackageEntry {
    use crate::stdlib::features::{
        annotations, blocks, cells, citations, defterm, floats, graphics, headings, lists, math,
        metadata, numbering, quote, theorems, toc, userdefs, xnotes,
    };
    fn take<C: Clone + 'static>(settings: &PackageSettings, feature: &str, into: &mut C) {
        if let Some(config) = settings.config::<C>(feature) {
            *into = config.clone();
        }
    }
    let mut config = StdlibConfig::new();
    take(settings, blocks::FEATURE, &mut config.blocks);
    take(settings, userdefs::FEATURE, &mut config.userdefs);
    take(settings, headings::FEATURE, &mut config.headings);
    take(settings, numbering::FEATURE, &mut config.numbering);
    take(settings, math::FEATURE, &mut config.math);
    take(settings, refs::FEATURE, &mut config.refs);
    take(settings, lists::FEATURE, &mut config.lists);
    take(settings, xnotes::FEATURE, &mut config.xnotes);
    take(settings, defterm::FEATURE, &mut config.defterm);
    take(settings, theorems::FEATURE, &mut config.theorems);
    take(settings, quote::FEATURE, &mut config.quote);
    take(settings, annotations::FEATURE, &mut config.annotations);
    take(settings, graphics::FEATURE, &mut config.graphics);
    take(settings, floats::FEATURE, &mut config.floats);
    take(settings, cells::FEATURE, &mut config.cells);
    take(settings, citations::FEATURE, &mut config.citations);
    take(settings, metadata::FEATURE, &mut config.metadata);
    take(settings, toc::FEATURE, &mut config.toc);
    entry.features.extend(
        standard_features(config).into_iter().filter(|feature| !settings.is_off(&feature.info().name)),
    );
    entry
}

/// The thirty-three standard features, in the order of [`add_features`], with
/// the configurable ones constructed from the fields of `config`.
fn standard_features(config: StdlibConfig) -> Vec<Arc<dyn FlmFeature>> {
    vec![
        textstyles::feature(),
        literals::feature(),
        Arc::new(Blocks::new(config.blocks)),
        index::feature(),
        refpoints::feature(),
        // The owner of the two counter slots stands before every feature that
        // fills them, so that the list is easy to follow, although the order
        // decides nothing here: the contributions to a slot are gathered over
        // the whole first round, wherever the slot is declared.
        Arc::new(Numbering::new(config.numbering)),
        Arc::new(Math::new(config.math)),
        Arc::new(refs::Refs::new(config.refs)),
        Arc::new(Headings::new(config.headings)),
        verbatim::feature(),
        Arc::new(Lists::new(config.lists)),
        Arc::new(XnotesFeature::new(config.xnotes)),
        href::feature(),
        Arc::new(Defterm::new(config.defterm)),
        Arc::new(Theorems::new(config.theorems)),
        Arc::new(Quote::new(config.quote)),
        Arc::new(AnnotationsFeature::new(config.annotations)),
        Arc::new(Graphics::new(config.graphics)),
        Arc::new(Floats::new(config.floats)),
        Arc::new(Cells::new(config.cells)),
        Arc::new(Citations::new(config.citations)),
        input::feature(),
        Arc::new(Userdefs::new(config.userdefs)),
        lowering::feature(),
        Arc::new(Metadata::new(config.metadata)),
        Arc::new(Toc::new(config.toc)),
        // The owner of the pieces slot and option stands before the backends
        // that read them, so that the list is easy to follow, although the
        // order decides nothing here.
        pieces::feature(),
        text::feature(),
        latex::feature(),
        latex_recomposed::feature(),
        latex_rendered::feature(),
        html::feature(),
        check_feature(),
    ]
}

/// The `check` feature: it declares the collection [`VALIDATED`]
/// (`flm.validated`) and the workflow [`CHECK_WORKFLOW`] (`check`), which
/// demands that collection, and nothing else.
///
/// The feature declares no element and no stage. A program that registers its
/// own features without the rest of the standard features can register this one
/// beside them ([`check_feature`]) to get the `check` workflow over the checks its
/// features add to the collection.
///
/// The workflow of every standard backend demands [`VALIDATED`] too, so a
/// registry that holds a standard backend feature must hold this feature: without
/// it, the registry build fails with an error that gives the backend's workflow
/// and the missing name `flm.validated`. See the [module
/// documentation](self#every-workflow-validates-the-collection-flmvalidated).
#[derive(Debug, Default, Clone, Copy)]
pub struct CheckWorkflow;

impl FlmFeature for CheckWorkflow {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(CHECK_FEATURE, "The check workflow").docs(
            "The collection `flm.validated`, which every check joins, and the `check` \
             workflow, which demands it: the document is validated and no output is written.",
        )
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        b.collection(CollectionDef::new(VALIDATED).docs(
            "Every check the registry's features add has run. The standard features add \
             `flm.blocks.contract-checked`, `flm.refs.check-labels`, \
             `flm.theorems.check-proofs`, `flm.floats.check-handlers`, `flm.citations.check`, \
             `flm.metadata.read` and `flm.input.spliced`; the feature that processes mathematics \
             adds its check (`math-passthrough` adds `flm.math.content`). Demanding the \
             collection demands every member.",
        ))?;
        b.workflow(
            WorkflowDef::new(CHECK_WORKFLOW)
                .demand(VALIDATED)
                .docs("validate the document: run every check the features add, and write no output"),
        )?;
        Ok(())
    }
}

/// Returns the [`CheckWorkflow`] feature, ready to be listed in a package entry or
/// registered beside the features whose checks the collection `flm.validated`
/// gathers.
pub fn check_feature() -> Arc<dyn FlmFeature> {
    Arc::new(CheckWorkflow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_feature_declares_the_collection_and_the_workflow() {
        let info = CheckWorkflow.info();
        assert_eq!(info.name, CHECK_FEATURE);
        assert_eq!(VALIDATED, "flm.validated");
        assert_eq!(CHECK_WORKFLOW, "check");
    }

    #[test]
    fn add_features_adds_the_standard_features_once_each_in_order() {
        let entry = add_features(PackageEntry::new("std"), StdlibConfig::new());
        assert_eq!(entry.name, "std");
        assert!(entry.uses.is_empty());
        let names: Vec<String> =
            entry.features.iter().map(|feature| feature.info().name.to_string()).collect();
        assert_eq!(
            names,
            [
                "textstyles", "literals", "blocks", "index", "refpoints", "numbering", "math",
                "refs", "headings", "verbatim", "lists", "xnotes", "href", "defterm", "theorems",
                "quote",
                "annotations",
                "graphics",
                "floats",
                "cells",
                "citations",
                "input",
                "userdefs", "lowering", "metadata", "toc", "pieces", "text", "latex", "latex-recomposed", "latex-rendered", "html",
                "check"
            ]
        );
        assert_eq!(names.len(), 33);
    }

    #[test]
    fn the_configuration_builders_set_their_fields() {
        use crate::stdlib::features::numbering::CounterStyleDecl;
        let config = StdlibConfig::new()
            .blocks(BlocksConfig::no_typography())
            .userdefs(UserdefsConfig::new().recursion_limit(3))
            .headings(HeadingsConfig::new().run_in_levels([4, 5]))
            .numbering(NumberingConfig::new().style(CounterStyleDecl::new("a.style")));
        assert!(!config.blocks.auto_unicode_quotes);
        assert_eq!(config.userdefs.recursion_limit, 3);
        assert!(config.headings.heading("subparagraph").is_some_and(|kind| kind.run_in));
        assert_eq!(config.numbering.styles.len(), 1);
    }
}
