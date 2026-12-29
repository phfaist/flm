//! This module defines the feature `compose`, which assembles the entry artifact of each
//! output through a *compose template*, along with the conditions that the feature
//! reports.
//!
//! The *entry artifact* of an output is the artifact that represents the output as a
//! whole, such as the HTML page or the recomposed LaTeX document ([`ArtifactSet`]). A
//! backend writes the parts of the entry artifact, called *output regions*, into the table
//! `flm.output.<backend>.regions` ([`Regions`]). The output regions are the document's
//! content, each piece placed before or after the content (such as the title or the list
//! of footnotes), and on HTML the stylesheets, the scripts, the page title and the
//! language ([`crate::core::region`]). The final stage of the backend assembles the entry
//! artifact from the output regions in a fixed layout.
//!
//! A compose template is a text with named places for the output regions, written in the
//! language of a *template engine*. For instance, in an HTML compose template written for
//! a Jinja-like template engine, the author writes `{{ regions.content }}` where the
//! document's content goes.
//! The feature `compose` registers a stage for each output, called the *composer* of the
//! output, which applies the chosen compose template to the output regions in place of
//! the backend's final stage. A program thus decides what surrounds the document's
//! content, such as the header and the navigation of an HTML page.
//!
//! # Using the feature in a host
//!
//! The feature `compose` is not among the standard features that
//! [`stdlib::add_features`](crate::stdlib::add_features) adds. A host that assembles its
//! outputs through compose templates adds [`ComposeFeature`] to its registry, and
//! contributes the compose templates and the template engines that it offers (see
//! [below](self#template-engines-and-compose-templates)).
//!
//! The composer of an output provides the same capability as the backend's final stage.
//! The plan request of the output must therefore prefer one of the two stages; otherwise,
//! building the plan fails with
//! [`PlanError::Contested`](crate::core::plan::PlanError::Contested). When a host prepares
//! the plan of an output that a composer serves ([`served_output`]), it does the
//! following:
//!
//! 1. It adds the composer ([`stage_name`]) to the preferred stages of the plan request
//!    ([`Overrides::prefer`](crate::core::plan::Overrides::prefer)).
//! 2. It selects the pieces of the render from the chosen compose template, with
//!    [`chosen_template`] and [`select_pieces`] (see [Which pieces a render
//!    builds](self#which-pieces-a-render-builds)).
//! 3. It checks the names that the chosen compose template lists, and adds the lowering
//!    rules that this compose template prefers to the plan request, after the rules that the
//!    caller or the workflow prefers. The function [`check_and_prefer_rules`] does both (see
//!    [Which lowering rules a compose template
//!    prefers](self#which-lowering-rules-a-compose-template-prefers) and [Names that no
//!    feature declares](self#names-that-no-feature-declares)). If it returns an error, the
//!    host reports the error and builds no plan.
//!
//! In a registry without the feature `compose`, the backend's final stage assembles each
//! output.
//!
//! # Template engines and compose templates
//!
//! This module declares two service slots ([`crate::core::services`]) in the feature
//! `compose`. The features of any package can contribute to these service slots:
//!
//! - [`ENGINES_SLOT`] (`flm.compose.engines`) takes the template engines
//!   ([`TemplateEngine`]). The feature `compose` contributes the template engine
//!   `content-only` ([`engines`]), which writes the pieces and the content with nothing
//!   around them. A host contributes the template engines of the template languages that
//!   it supports.
//! - [`TEMPLATES_SLOT`] (`flm.compose.templates`) takes the compose templates
//!   ([`Template`]), each with a name and the output that it serves. The feature `compose`
//!   contributes one compose template named `none` for each of the outputs `html`, `text`,
//!   `latex-recomposed` and `latex-rendered`, applied by the template engine
//!   `content-only` ([`none_templates`]). Their package is the name given to
//!   [`ComposeFeature::new`]. [`Template::from_data`] creates a compose template from a
//!   description given as data, such as the `flmtemplate.yaml` file of a compose template
//!   of an extension.
//!
//! A feature of another package contributes to these service slots as a peer
//! ([`FeatureBuilder::peer_slot`]). The registry then still builds when the feature
//! `compose` is switched off.
//!
//! # Which compose template an output uses
//!
//! The render option `template` of the feature `compose` ([`ComposeOptions::template`])
//! gives the compose template of each output. It is either one name, used for every output,
//! or a map from the name of an output to the name of its compose template. An output for
//! which it gives no name uses the compose template `none` ([`DEFAULT_TEMPLATE`]). The
//! default is the empty map, so that every output uses `none` when no source of settings
//! contains `template`.
//!
//! The setting `template` carries the mark [`Mark::MergeObjectKeyValues`]. The maps that
//! several sources of settings contain are therefore combined output by output, and one
//! name replaces the values of the lower sources. A map in a source above one name replaces
//! this name: an output that the map does not contain then uses `none`. For instance, a host
//! whose own defaults contain `{html: page, text: page}` gives an author who writes
//! `{html: article}` the compose template `article` on HTML and `page` on plain text.
//!
//! # The settings of a compose template
//!
//! A compose template can have settings of its own, such as the document class of a LaTeX
//! compose template. Their values are given with the render option `template_config` of
//! the feature `compose`, by output and by compose template
//! ([`ComposeOptions::template_config`]), as in
//! `template_config.latex-rendered.simple.documentclass`. The sources of settings are
//! combined key by key: when one source contains a value for one setting of a compose
//! template, the values that lower sources contain for its other settings remain in
//! effect.
//!
//! If you write a feature that contributes a compose template, declare the settings of the
//! compose template in that feature with [`declare_settings`], from the JSON Schema of the
//! settings ([`Template::settings`]). This schema contains the type, the description and
//! the default of each setting. During the combination of the sources of settings, a key
//! that is not among the `properties` of the schema is left out, with a warning
//! ([`EntryDecl`](crate::core::settings::EntryDecl)).
//!
//! The compose template reads its settings as the value `config`: its defaults
//! ([`Template::config`]), with the values given in `template_config` written over them.
//!
//! # The composer of an output
//!
//! The feature registers a composer for each output that is made of output regions, that
//! is, for each regions output ([`RegionsOutput`]) contributed to the service slot
//! `flm.output.regions` ([`REGIONS_SLOT`]). A regions output contains the name of the table
//! of the output regions and the capability that the backend's final stage provides. The
//! feature registers the composers after every feature of the registry has registered, so
//! that the outputs of every backend of the registry are served.
//!
//! The composer of an output is the stage `flm.compose.<output>` ([`stage_name`]). It
//! writes the output's artifact set into the same table as the backend's final stage, in
//! the following steps:
//!
//! 1. It looks up the compose template that the author of the document, or the person who
//!    runs the render, selected for the output with the render option [`ComposeOptions`],
//!    or `none` ([`DEFAULT_TEMPLATE`]) if no compose template is selected
//!    ([`chosen_template`]).
//! 2. It applies the compose template, with its template engine, to the values listed
//!    [below](self#what-a-compose-template-reads).
//! 3. It adds the result as the entry artifact to the output's artifact set, together with
//!    the files that other stages write beside the entry artifact (such as the style file
//!    of the recomposed LaTeX and the copies of images) and the files that the compose
//!    template ships ([`ArtifactSet::insert_entry_with`]).
//!
//! If a step fails, the composer reports the error [`TemplateFailed`], and the output is
//! not made. The composer reports each warning of the template engine as
//! [`TemplateWarning`], and each piece that the compose template requires and does not
//! accept as [`RequiredPieceNotAccepted`]; the output is then still made.
//!
//! # What a compose template reads
//!
//! The composer passes the following values to the template engine ([`TemplateContext`]).
//! A template engine makes them available to the compose template under these names.
//!
//! | Name | Value |
//! |---|---|
//! | `regions` | A map from the name of each output region to its text, such as `regions.content` for the document's content. [The region names](crate::core::region#the-region-names) lists the output regions of each backend. On HTML, the content and each piece are wrapped in a `<div>` element ([below](self#on-html-one-element-per-region-and-the-composers-table)). |
//! | `pieces` | A map from the name of each piece placed during the render that has an output region to the piece ([`PieceValue`]), in the order of the output regions. A piece with nothing to write, such as the list of the footnotes of a document without footnotes, has no region. A piece has the keys `text` (its text in the output's format, as in `regions`), `words` (its text as plain characters) and `place` (`before-content` or `after-content`). |
//! | `tables` | A map from the name of each table that the compose template reads to the data form of the table ([below](self#the-tables-a-compose-template-reads)). |
//! | `metadata` | The document's metadata ([`DocMeta`]), as [`template_value`] gives it: `title`, `author`, `date`, and every other key of the metadata, in the order written. `author` is a list with one map per author, with the keys `name`, `affiliation` (a list), `email` (if the author has one), `note` (a list), and the author's other keys. A value of `title`, `author` or `date` that does not have the form of the feature's default field, which another declaration of the field may admit, is given as written. The title, the date, and the name, the affiliations and the notes of an author are FLM source as the author wrote it, such as `A \emph{fine} paper`. To write the title, use the piece instead: `pieces["flm.metadata.title"].text`, or `.words` for plain text. |
//! | `config` | The compose template's own settings ([above](self#the-settings-of-a-compose-template)). |
//! | `artifacts` | A map from the name of each file or folder that the compose template ships to its path ([below](self#files-a-compose-template-ships)). For instance, `artifacts.style` gives `paper-style.css`. The path of a folder has no trailing slash, so a page writes `{{ artifacts.icons }}/check.svg`. |
//!
//! A template engine reports an error when the compose template refers to a value that is
//! not provided, such as an output region that the output does not have. The compose
//! template then cannot be applied.
//!
//! # The tables a compose template reads
//!
//! A *table* contains data that one stage writes and other stages read, such as the
//! numbers of the sections or the anchors of the elements that can be referred to
//! ([`crate::core::data::table`]). A compose template can list the names of tables in its
//! description ([`Template::reads`]). It then receives these tables in the map `tables`,
//! each under its name. For instance, a compose template that states how many headings the
//! table of contents contains lists the table `flm.toc.entries`
//! ([`toc::ENTRIES`](crate::stdlib::features::toc::ENTRIES)). Any table of the registry can
//! be listed, including the tables of extensions.
//!
//! Each table is given in its *data form*, which is the plain data that [`Table::project`]
//! writes for it. The documentation of the value type of a table describes its keys. In
//! this data:
//!
//! - A node is given by a text such as `flm.heading@1:1 tree#0/5`. The part before the
//!   space describes the node (its element, and its line and column in its own source
//!   text). The part after the space is the address of the node, which identifies the node
//!   among all nodes of the document. [`ProjectCx::node_ref`] describes both parts.
//! - A reference point is given by the text of its node, followed by `#` and the index of
//!   the reference point among those of the node, such as `flm.heading@1:1 tree#0/5#0`. The
//!   keys of the table `flm.anchors` and the field `point` of an entry of
//!   `flm.toc.entries` are such texts, so a compose template can look up the anchor of an
//!   entry under its `point`.
//! - A tree is given by its identifier, such as `tree#0`, and a [synthesized
//!   value](crate::guide::concepts_overview#synthesized-values) by its plain text.
//! - Bytes, such as the content of a file of an artifact set, are a map with the key
//!   `$bytes`, whose value is the bytes encoded in base64.
//!
//! The composer declares a required read ([`needs`](Stage::needs)) of each listed table,
//! except the external tables and the tables that the composer writes itself, which are
//! described below. A plan that contains the composer therefore also contains the stage
//! that writes the table, and runs it before the composer. A host has nothing to do for
//! these tables when it prepares the plan. As for every required read, building the plan
//! fails if the table cannot be obtained: for instance, if no stage writes it
//! ([`PlanError::Unsatisfiable`](crate::core::plan::PlanError::Unsatisfiable)), or if the
//! stage that writes it depends on the composer
//! ([`PlanError::Cycle`](crate::core::plan::PlanError::Cycle)).
//!
//! A compose template can also list an external table, such as `flm.refs.external-index`
//! ([`EXTERNAL_INDEX`](crate::stdlib::features::refs::EXTERNAL_INDEX)). No stage writes an
//! external table: a host that has a value for it installs this value when it constructs
//! the run ([`Externals`](crate::core::run::Externals)). The composer declares an optional
//! read of an external table, so the compose template is also applied in a run without a
//! value for the table.
//!
//! A listed name has no key in `tables` in two cases:
//!
//! - The name is not the name of a table of the registry. A compose template can therefore
//!   list a table of a feature that is not always registered.
//! - The name is the name of an external table, and the host installed no value for this
//!   table in the run.
//!
//! A compose template can test whether a key is present. It cannot tell the two cases
//! apart.
//!
//! A compose template may not list a table that the composer of its output writes, because
//! the composer writes its tables after it has applied the compose template. These tables
//! are the artifact set of the output, such as `flm.output.html.document`, and on HTML also
//! the table [`HTML_REGIONS`]. If a compose template lists one of them, the plan is built,
//! and the composer reports the error [`TemplateFailed`] when it runs.
//!
//! # Files a compose template ships
//!
//! A compose template can ship files with the output, such as a stylesheet, a script or a
//! logo. The composer adds these files to the output's artifact set, and the entry artifact
//! refers to each of them ([`Artifact::refs`]). There are two ways to ship files: the author
//! of the compose template lists them in its description, or the template engine ships them
//! while it applies the compose template
//! ([below](self#a-file-shipped-while-the-template-is-applied)).
//!
//! The author of a compose template lists the files to ship under the key `artifacts` of
//! its description ([`Template::from_data`], [`Template::artifacts`]). Each file has a name,
//! and its identity in the artifact set is `compose:<name>`. The composer obtains
//! the path of each file from the program's artifact namer ([`ArtifactNamer`], contributed
//! to the service slot `flm.artifacts.namer`), and gives the paths to the compose template
//! as the value `artifacts`. A path is relative to the location of the output. A compose
//! template that ships files therefore cannot be applied when no artifact namer is
//! contributed.
//!
//! A file whose entry in the description has `template: true` is applied as a template of
//! the same template engine before it is written ([`TemplateEngine::render_text`]). It is
//! applied to the same values as the compose template, except that
//! [`TemplateContext::html`] is `true` only for a file of the media type `text/html`.
//!
//! The composer obtains the list of the files to ship from [`TemplateEngine::artifacts`],
//! once for each application of the compose template. By default, this method returns the
//! list of the description. A template engine for which the files of a compose template
//! are known only when the compose template is applied returns these files instead.
//!
//! An entry of the description can also ship a whole folder, with the key `dir` in place of
//! `file` ([`TemplateArtifact::Folder`]). The folder is shipped with every file under it,
//! at any depth, as one folder artifact ([`Artifact::folder`]). The compose template
//! receives the path of the folder, which has no extension and no trailing slash. The
//! files of a folder are never applied as templates, and the media type of each file is
//! derived from its extension.
//!
//! ## A file shipped while the template is applied
//!
//! The author of a compose template can also ship a file, such as a font, from the text of
//! the compose template, if the language of the template engine allows it. The template
//! engine ships such a file
//! ([`ShippedFile`]) with [`TemplateShipper::ship`], and writes the path that this method
//! returns into its result. The composer gives a [`TemplateShipper`] to each call of the
//! template engine's methods. A file that is shipped twice during one application, with
//! the same stem, content and media type, is added only once, under one path. The composer
//! adds the shipped files to the output's artifact set after the files of the description,
//! in the order in which they were first shipped. When no artifact namer is contributed,
//! `ship` returns an error, and the compose template cannot be applied.
//!
//! A template engine reports a warning with [`TemplateShipper::warn`], for instance when it
//! uses a kept copy of a downloaded file that could not be downloaded again. The composer
//! reports each distinct warning once per application as [`TemplateWarning`], whether or
//! not the compose template can be applied.
//!
//! # Files a compose template includes
//!
//! The language of a template engine can let a text include other files: a file applied
//! as a template of the same template engine, to the same values, or a file whose text is
//! written unchanged. The template engine reads an included file when the compose template
//! is applied. The name of an included file can therefore be computed, and the description
//! does not list the included files.
//!
//! Each text of a compose template has a *place*: the *qualified path* of the file from
//! which the text was read, which is a path that begins with a root, such as
//! `std:templates/html/simple/simple.html` or `ext+NAME:templates/html/page/page.html`
//! ([`Template::source`], and the field `source` of [`TemplateArtifact::File`]). A template
//! engine resolves a path without a root, written in a text, relative to the folder of the
//! text's place. This crate reads no file itself: the template engine reads the included
//! files through the program that provides the template engine.
//!
//! # On HTML: one element per region, and the composer's table
//!
//! On HTML, the composer wraps the content and each piece in a `<div>` element whose `id`
//! is derived from the region's name ([`region_id`]), such as `flm-region-content` or
//! `flm-region-flm.metadata.title`. The composer wraps them before it applies the compose
//! template, so these elements are present whichever compose template is used.
//!
//! The composer also writes the table [`HTML_REGIONS`] ([`ComposedRegions`]). This table
//! contains:
//!
//! - the HTML inside the element of the content and of each piece;
//! - the words of the page's title (the output region `title`);
//! - the rest of the page, called the *skeleton*: the page with the elements of the
//!   content and of the pieces left empty, and with an empty title. The skeleton contains
//!   everything else, such as the stylesheets, the scripts, the language, the compose
//!   template's own markup, and the words of a piece wherever they appear in the page.
//!
//! The entries of the table and the skeleton together make up the whole page. Two builds
//! of a document that differ therefore differ either in the skeleton or in an entry of the
//! table. A live preview can compare two builds in this way: it applies a change of one
//! entry in place, by the `id` of the element or as the page's title, and treats a change
//! of the skeleton as a change of the whole page.
//!
//! # Which pieces a render builds
//!
//! A *piece* is a part of the output that a backend places before or after the
//! document's content, such as the title, the list of footnotes or the bibliography
//! ([`crate::core::piece`]). A compose template accepts a set of pieces
//! ([`Template::accepts`]). When a host prepares the plan of an output, it sets the
//! selection of pieces of the output's backend to the pieces that the chosen compose
//! template accepts, with [`select_pieces`]. A piece that the compose template does not
//! accept is then not placed, and has no region. A piece that is a value, such as the
//! title, is then not built at all. A piece that is a tree of the document, such as the
//! list of footnotes or the table of contents, is lowered with the other trees of the
//! document in every render, and its content is then built, except on the recomposed
//! LaTeX, which writes neither the lists nor the table of contents.
//!
//! A compose template can also require pieces ([`Template::requires`]). [`select_pieces`]
//! adds the required pieces to the pieces placed during the render, including pieces that
//! are not placed by default, such as the table of contents `flm.toc`. The backend places
//! a required piece only if the compose template also accepts it: a required piece that
//! the compose template does not accept is not placed, and the composer reports it as
//! [`RequiredPieceNotAccepted`]. The method [`needs`](Stage::needs) of the composer
//! returns the table of each required piece that is a value among the tables that the
//! composer reads. A plan in which no stage provides such a piece therefore fails to
//! build, with an error that gives the name of the piece. Each required piece must be
//! declared by a feature of the registry ([below](self#names-that-no-feature-declares)).
//!
//! # Which lowering rules a compose template prefers
//!
//! A *lowering rule* writes one element of the document as nodes of the presentation
//! vocabulary ([`crate::core::lowering`]). When several lowering rules can write the same
//! element, the plan selects one of them for each backend
//! ([`SelectedRules`](crate::core::plan::SelectedRules)). A compose template can state in
//! its description which lowering rules it prefers ([`Template::lowering`]), so that the
//! content that it receives has the form that its layout needs. For instance, a compose
//! template that places the number of each heading in a column of its own prefers the rule
//! `flm.heading.lower.parts`
//! ([`headings::PARTS_RULE`](crate::stdlib::features::headings::PARTS_RULE)), which writes
//! the number and the title of a heading without the text that otherwise joins them.
//!
//! When a host prepares the plan of an output, it adds these rules to the plan request with
//! [`check_and_prefer_rules`]. The rules are placed after those that the plan request
//! already prefers on the backend of the output, which come from the caller or from the
//! workflow. A preference of the caller or of the workflow for an element therefore takes
//! precedence over a preference of the compose template for the same element.
//!
//! A plan selects the lowering rules once for each backend. The rules that a compose
//! template prefers therefore also apply to the other outputs of the same backend in the
//! plan. A compose template that prefers a rule can only be used with a registry that
//! contains this rule ([below](self#names-that-no-feature-declares)).
//!
//! # Names that no feature declares
//!
//! The description of a compose template lists pieces, lowering rules and tables by name. A
//! listed name may be one that no feature of the registry declares, for instance because
//! the name is mistyped, or because the feature that declares it is switched off. The
//! effect depends on the list:
//!
//! - In `requires` and `lowering`, such a name is an error. [`check_and_prefer_rules`]
//!   returns it as an [`UndeclaredName`], which contains the name, the key of the
//!   description and the compose template, and leaves the plan request as it is. A host can
//!   thus report the error before it builds the plan. The function [`check_names`] makes
//!   the same check alone.
//! - In `accepts`, such a name is ignored ([`accepted_pieces`]).
//! - In `reads`, such a name is ignored, and has no key in the value `tables`
//!   ([above](self#the-tables-a-compose-template-reads)).
//!
//! A caller can also build a plan without this check. If the compose template then requires
//! a piece that no feature declares, the composer reports the error [`TemplateFailed`] when
//! it runs, and the output is not made.

pub mod engines;

use std::collections::BTreeMap;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use crate::core::artifact::{
    Artifact, ArtifactId, ArtifactNamer, ArtifactRef, ArtifactSet, NamingScope, RelPath, digest_name, media_type_of,
    name_safe,
};
use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, Table, TableHandle, TableName};
use crate::core::piece::PieceDecl;
use crate::core::plan::{PlanCx, PlanRequest};
use crate::core::region::{self, Region, Regions, RegionsOutput};
use crate::core::registry::{BuildError, FeatureBuilder, FeatureInfo, Finalizer, FlmFeature, FlmRegistry, TableEntry};
use crate::core::run::StageCx;
use crate::core::services::Arity;
use crate::core::settings::{Mark, SettingsDecl, SettingsError, SettingsErrorKind, rewrite_marked, sort_marked};
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::dump::project::StageProjection;
use crate::lang::{FlmOrigin, FlmSpan};
use crate::model::digest::Fnv1a64;
use crate::model::names::{CapName, Name, RuleName};
use crate::model::options::{Bind, OptionKey, hash_value};
use crate::stdlib::backends::pieces::{self as core_pieces, PiecesRenderOptions};
use crate::stdlib::backends::{html, latex_recomposed, latex_rendered, text};
use crate::stdlib::backends::html::escape::escape_attr_into;
use crate::stdlib::backends::lowering::{NAMER_SLOT, REGIONS_SLOT};
use crate::stdlib::features::metadata::{template_value, DocMeta};
use crate::techy::error::{Diagnostic, DiagnosticInfo};
use crate::techy::serialize::SerialValue;
use crate::techy::source::{Source, SourceSpan};
use serde_json::{Map, Value};

pub use engines::{CONTENT_ONLY, ContentOnlyEngine};

/// The name under which the feature is registered, `compose`.
pub const FEATURE: &str = "compose";

/// The name of the service slot `flm.compose.engines`, which takes any number of template
/// engines ([`TemplateEngine`]).
///
/// A compose template refers to its template engine by name ([`Template::engine`]). If
/// several template engines have this name, the composer uses the one contributed by the
/// feature placed last in the feature order.
pub const ENGINES_SLOT: &str = "flm.compose.engines";

/// The name of the service slot `flm.compose.templates`, which takes any number of compose
/// templates ([`Template`]), each with a name and the output it serves.
pub const TEMPLATES_SLOT: &str = "flm.compose.templates";

/// The name of the compose template used for an output when no name is given for that
/// output in the render option [`ComposeOptions::template`], `none`.
///
/// The feature `compose` contributes a compose template of this name for each of the
/// outputs `html`, `text`, `latex-recomposed` and `latex-rendered` ([`none_templates`]). For
/// any other output, if no feature contributes a compose template named `none`, the composer
/// of the output reports [`TemplateFailed`].
pub const DEFAULT_TEMPLATE: &str = "none";

/// The prefix of the `id` of the `<div>` element that contains an output region on an HTML
/// page, `flm-region-` (see [`region_id`]).
pub const REGION_ID_PREFIX: &str = "flm-region-";

/// The name of the table `flm.compose.html.regions` ([`ComposedRegions`]), which the
/// composer of an HTML output writes.
///
/// The table contains the HTML of the content and of each piece of the page, the words of
/// the page's title, and the rest of the page. See the [module
/// documentation](self#on-html-one-element-per-region-and-the-composers-table).
pub const HTML_REGIONS: TableName<ComposedRegions> = TableName::new("flm.compose.html.regions");

/// The error that is reported when the chosen compose template cannot be applied to an
/// output (`flm.compose.template-failed`).
///
/// Reported by the composer of the output (the stage `flm.compose.<output>`) when a step of
/// the application fails. For instance, the error is reported when no compose template of
/// the chosen name serves the output ([`chosen_template`]), when the compose template
/// requires a piece that no feature declares (see [Names that no feature
/// declares](self#names-that-no-feature-declares)), when the template engine that the
/// compose template refers to is not contributed, when the template engine returns an
/// error, or when the compose template ships files and no artifact namer is contributed
/// (see [Files a compose template ships](self#files-a-compose-template-ships)).
///
/// The output is then not made. If the failure occurs after the entry artifact has been
/// added to the output's artifact set, the output is made: for instance, a file of the
/// compose template that cannot be added to the artifact set is left out of the output.
///
/// The message of the error is the description of the failure ([`detail`](Self::detail)),
/// followed by the names of the compose template and of the output in brackets. For
/// instance, the message about a missing template engine is `Missing template engine
/// ‘minijinja’ [in compose template ‘simple’ for output ‘html’]`. If you write a template
/// engine, begin its error messages with a capital letter and state the problem first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateFailed {
    /// The name of the chosen compose template, or `None` if the render option
    /// [`ComposeOptions`] could not be read.
    pub template: Option<String>,
    /// The name of the output.
    pub output: String,
    /// The description of the failure, such as the error message of the template engine.
    pub detail: String,
}

impl fmt::Display for TemplateFailed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.template {
            Some(template) => write!(
                f,
                "{} [in compose template ‘{template}’ for output ‘{}’]",
                self.detail, self.output
            ),
            None => write!(f, "{} [in output ‘{}’]", self.detail, self.output),
        }
    }
}

impl DiagnosticInfo for TemplateFailed {
    const IDENTIFIER: &'static str = "flm.compose.template-failed";
}

/// Warning raised when a template engine reports a problem while it applies a compose
/// template (`flm.compose.template-warning`).
///
/// A template engine reports such a problem with [`TemplateShipper::warn`], for instance
/// when it uses a kept copy of a downloaded file that could not be downloaded again.
/// Reported by the composer of the output (the stage `flm.compose.<output>`) once for each
/// distinct problem of an application, in the order in which the template engine first
/// reported it. The warning does not prevent the output from being made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateWarning {
    /// The name of the compose template.
    pub template: String,
    /// The name of the output.
    pub output: String,
    /// The text of the warning, as given by the template engine.
    pub detail: String,
}

impl fmt::Display for TemplateWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [in compose template ‘{}’ for output ‘{}’]", self.detail, self.template, self.output)
    }
}

impl DiagnosticInfo for TemplateWarning {
    const IDENTIFIER: &'static str = "flm.compose.template-warning";
}

/// Warning raised when a compose template requires a piece that it does not accept
/// (`flm.compose.required-piece-not-accepted`).
///
/// A piece listed in [`Template::requires`] and not in [`Template::accepts`] is not
/// placed on the backend of the output, so the compose template does not receive it
/// (see [Which pieces a render builds](self#which-pieces-a-render-builds)). Reported by
/// the composer of the output (the stage `flm.compose.<output>`) once for each such
/// piece, in the order of [`Template::requires`]. The warning does not prevent the output
/// from being made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequiredPieceNotAccepted {
    /// The name of the compose template.
    pub template: String,
    /// The name of the output.
    pub output: String,
    /// The name of the required piece, as the compose template lists it.
    pub piece: String,
}

impl fmt::Display for RequiredPieceNotAccepted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Required piece ‘{}’ not included: the template does not list it in ‘accepts’ [in compose \
             template ‘{}’ for output ‘{}’]",
            self.piece, self.template, self.output
        )
    }
}

impl DiagnosticInfo for RequiredPieceNotAccepted {
    const IDENTIFIER: &'static str = "flm.compose.required-piece-not-accepted";
}

// --- the outputs the composer serves ---------------------------------------------------------

/// Returns the regions output ([`RegionsOutput`]) of the output `output` of `registry`, or
/// `None` if `registry` has no such output or if the output is not made of output regions.
/// A composer serves exactly the outputs for which this function returns a regions output.
///
/// The function returns the regions output, among those contributed to the service slot
/// [`REGIONS_SLOT`], whose artifact-set table ([`RegionsOutput::document`]) is the table of
/// the artifact set of `output`. The regions output can therefore have another name than
/// `output`, when the final stages of two outputs write their artifact sets to the same
/// table. Use
/// the name of the returned regions output ([`RegionsOutput::output`]) with [`stage_name`]
/// and [`chosen_template`]. If several regions outputs have the table of `output`, the one
/// contributed by the feature placed last in the feature order is returned.
pub fn served_output<'r>(registry: &'r FlmRegistry, output: &str) -> Option<&'r RegionsOutput> {
    let table = &registry.output(output)?.def.table;
    registry
        .services()
        .services_by_precedence_named::<RegionsOutput>(REGIONS_SLOT)
        .find(|served| &served.document == table)
}

/// Returns whether `output` is written by the HTML backend. On HTML, the composer wraps
/// the content and each piece in a `<div>` element ([`region_element`]), and writes the
/// table [`HTML_REGIONS`].
fn is_html(output: &RegionsOutput) -> bool {
    output.backend.as_str() == html::BACKEND
}

/// Returns the name of the composer of the output `output`, `flm.compose.<output>`. The
/// composer is the stage that assembles the output through a compose template.
///
/// A host adds this stage to the preferred stages of the plan request of the output (see
/// [Using the feature in a host](self#using-the-feature-in-a-host)).
pub fn stage_name(output: &str) -> String {
    format!("flm.compose.{output}")
}

/// Returns the `id` of the `<div>` element that contains the output region `name` on an
/// HTML page: [`REGION_ID_PREFIX`] followed by the name of the region, unchanged.
///
/// Distinct region names therefore give distinct identifiers, and the name of a region is
/// its identifier without the prefix.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::compose::region_id;
///
/// assert_eq!(region_id("content"), "flm-region-content");
/// assert_eq!(region_id("flm.metadata.title"), "flm-region-flm.metadata.title");
/// assert_ne!(region_id("a.b-c"), region_id("a-b.c"));
/// ```
pub fn region_id(name: &str) -> String {
    format!("{REGION_ID_PREFIX}{name}")
}

/// Returns `inside` wrapped in the `<div>` element of the output region `name`, whose `id`
/// is [`region_id`] of `name`, escaped as an attribute value. An empty `inside` gives an
/// empty element; otherwise, `inside` is placed on lines of its own.
fn region_element(name: &str, inside: &str) -> String {
    let mut id = String::new();
    escape_attr_into(&mut id, &region_id(name));
    if inside.is_empty() {
        format!("<div id=\"{id}\"></div>")
    } else {
        format!("<div id=\"{id}\">\n{inside}\n</div>")
    }
}

// --- templates and engines ---------------------------------------------------------------------

/// The pieces that a compose template accepts ([`Template::accepts`]).
///
/// A host selects the pieces of a render of the compose template's output from the
/// accepted pieces, with [`select_pieces`]. The other pieces are then not placed, and
/// those that are values are not built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accepts {
    /// Every piece declared in the registry.
    All,
    /// Only the pieces with these names.
    Only(Vec<Name>),
}

/// The delimiters of a compose template written in a Jinja-like template language, such as
/// the language of the template engine `minijinja` of the `flm` program.
///
/// By default, a Jinja-like template engine uses the delimiters `{% %}` for a statement,
/// `{{ }}` for a value and `{# #}` for a comment. A compose template whose output uses
/// these characters itself, such as a LaTeX document, can set other delimiters
/// ([`Template::delimiters`]), for instance `<<<` and `>>>` for a value. A template engine
/// whose language has no such delimiters ignores them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delimiters {
    /// The opening and the closing delimiter of a statement (by default `{%` and `%}`).
    pub block: (String, String),
    /// The opening and the closing delimiter of a value (by default `{{` and `}}`).
    pub variable: (String, String),
    /// The opening and the closing delimiter of a comment (by default `{#` and `#}`).
    pub comment: (String, String),
}

/// A `Template` is a compose template: a text with named places for the output regions of
/// one output, which a template engine applies to make the output's entry artifact (see
/// the [module documentation](self)).
///
/// A feature contributes a `Template` to the service slot [`TEMPLATES_SLOT`].
/// [`Template::from_data`] creates a `Template` from a description given as data.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    /// The name of the compose template. The author of a document, or the person who runs
    /// a render, selects a compose template by this name with the render option
    /// [`ComposeOptions::template`].
    pub name: String,
    /// The name of the package that contains the compose template, as it appears in
    /// messages, for instance `<identity>#<package>` for a package of an extension. The
    /// error about two compose templates with the same name and output gives the package
    /// of each.
    ///
    /// The code that creates the compose template gives this name. [`Template::from_data`]
    /// takes it as its first argument, and the compose templates `none` of the feature
    /// `compose` have the name given to [`ComposeFeature::new`].
    pub package: String,
    /// The name of the output that the compose template serves.
    pub output: String,
    /// The name of the template engine that applies the compose template
    /// ([`TemplateEngine::name`]).
    pub engine: String,
    /// The text of the compose template, in the language of its template engine. The text
    /// is empty for a template engine that reads no text, such as `content-only`.
    pub text: String,
    /// The place of the text: the qualified path of the file from which the text was read,
    /// such as `std:templates/html/simple/simple.html` (see [Files a compose template
    /// includes](self#files-a-compose-template-includes)). A template engine resolves a
    /// path without a root, written in the text, relative to the folder of this file.
    ///
    /// `None` if the text was not read from a file, for instance for a compose template
    /// created in code.
    pub source: Option<String>,
    /// The pieces that the compose template accepts. A host selects the pieces of a render
    /// of the compose template's output from these pieces, with [`select_pieces`]. The
    /// other pieces are then not placed, and those that are values are not built.
    pub accepts: Accepts,
    /// The pieces that the compose template requires. [`select_pieces`] adds them to the
    /// pieces placed during the render, including pieces that are not placed by default.
    /// A required piece is placed only if the compose template also accepts it
    /// ([`accepts`](Template::accepts)); for a required piece that it does not accept, the
    /// composer reports [`RequiredPieceNotAccepted`]. Each name must be the name of a piece
    /// that a feature of the registry declares: [`check_and_prefer_rules`] returns an error
    /// for any other name. A plan in which no stage provides a required piece fails to
    /// build.
    pub requires: Vec<Name>,
    /// The names of the lowering rules that the compose template prefers, most preferred
    /// first. [`check_and_prefer_rules`] adds them to the preferences of the plan request
    /// for the backend of the compose template's output (see [Which lowering rules a
    /// compose template prefers](self#which-lowering-rules-a-compose-template-prefers)). It
    /// returns an error if one of these names is not the name of a lowering rule of the
    /// registry.
    pub lowering: Vec<RuleName>,
    /// The names of the tables that the compose template reads. The composer passes the
    /// data form of each of these tables to the template engine
    /// ([`TemplateContext::tables`]). A name that is not the name of a table of the
    /// registry is ignored, and so is the name of an external table for which the host
    /// installed no value in the run (see [The tables a compose template
    /// reads](self#the-tables-a-compose-template-reads), which also states when a plan with
    /// a listed table fails).
    pub reads: Vec<CapName>,
    /// The default values of the compose template's own settings, by setting name. Other
    /// values can be given with the render option [`ComposeOptions::template_config`].
    /// [`Template::from_data`] takes these values from the `default` of each setting in
    /// [`settings`](Template::settings).
    pub config: Map<String, Value>,
    /// The JSON Schema of the compose template's own settings, or `None` if the compose
    /// template has no schema.
    ///
    /// The schema is an object schema. Each entry of its `properties` is one setting, with
    /// its type, its `description`, its `default` and its marks ([`Mark`]). Declare this
    /// schema with [`declare_settings`], in the feature that contributes the compose
    /// template. The schema then describes the entry `template_config.OUTPUT.NAME` of the
    /// settings of the feature `compose`. During the combination of the sources of
    /// settings, a key given under this entry that is not among the `properties` of the
    /// schema is left out, with a warning.
    ///
    /// For a compose template without a schema, the values given under the entry are
    /// passed to the compose template as they are written. [`Template::from_data`] always
    /// creates a schema.
    pub settings: Option<Value>,
    /// The delimiters of the language of the compose template, or `None` for the default
    /// delimiters of its template engine.
    pub delimiters: Option<Delimiters>,
    /// The files and folders that the compose template ships, in the order of its
    /// description (see [Files a compose template ships](self#files-a-compose-template-ships)).
    pub artifacts: Vec<TemplateArtifact>,
}

/// A file that a template engine ships while it applies a compose template
/// ([`TemplateShipper::ship`]).
///
/// The composer adds the file to the output's artifact set (see [A file shipped while the
/// template is applied](self#a-file-shipped-while-the-template-is-applied)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShippedFile {
    /// The stem of the file name, such as `notes` for `notes.css`. The composer derives the
    /// identity of the file, and therefore its path, from this stem and from a digest of
    /// the content and the media type.
    pub stem: String,
    /// The extension of the file name, without the dot, such as `css`.
    pub extension: String,
    /// The media type of the file, such as `text/css`.
    pub media_type: String,
    /// The content of the file.
    pub bytes: Vec<u8>,
}

/// A `TemplateShipper` is the interface through which a template engine ships files and
/// reports warnings while it applies a compose template.
///
/// The composer implements this trait. It creates one `TemplateShipper` for each
/// application of a compose template, and passes it to every call of
/// [`TemplateEngine::artifacts`], [`TemplateEngine::render`] and
/// [`TemplateEngine::render_text`] during that application.
pub trait TemplateShipper: Send + Sync {
    /// Records the warning `detail` for the composer, which reports it as a
    /// [`TemplateWarning`]. `detail` is a message for the person who runs the render, such
    /// as a message about the use of a kept copy of a downloaded file after its expiry.
    ///
    /// The application of the compose template continues. The composer reports each
    /// distinct `detail` once per application.
    fn warn(&self, detail: String);

    /// Ships `file` with the output, and returns the path of the file, relative to the
    /// location of the output, for the compose template to write (for instance in a
    /// `<link>` element). The composer adds the file to the output's artifact set once the
    /// compose template has been applied.
    ///
    /// Shipping a file with the same stem, content and media type again returns the same
    /// path, and the file is added only once.
    ///
    /// # Errors
    ///
    /// Returns an error message if the file cannot be shipped, which is the case when no
    /// artifact namer is contributed to the service slot `flm.artifacts.namer`
    /// ([`ArtifactNamer`]). The template engine returns this message as its own error, and
    /// the compose template cannot be applied.
    fn ship(&self, file: ShippedFile) -> Result<String, String>;
}

/// A file or a folder that a compose template ships with the output (see [Files a compose
/// template ships](self#files-a-compose-template-ships)).
///
/// [`Template::from_data`] creates one `TemplateArtifact` from each entry of the key
/// `artifacts` of the description of a compose template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateArtifact {
    /// A file, given with the key `file` of the description.
    File {
        /// The name of the artifact, which is its key in the description. The compose
        /// template reads the path of the file as `artifacts.<name>`. The identity of the
        /// file in the artifact set is `compose:<name>`.
        name: String,
        /// The extension of the file name, without the dot, such as `css`.
        extension: String,
        /// The media type of the file, such as `text/css`.
        media_type: String,
        /// Whether the file is applied as a template of the same template engine before it
        /// is written (the key `template` of the description). The result of the
        /// application is then the content of the shipped file.
        apply: bool,
        /// The content of the file, as read from the package of the compose template.
        bytes: Vec<u8>,
        /// The qualified path from which the file was read (see [Files a compose template
        /// includes](self#files-a-compose-template-includes)), or `None` if the content was
        /// not read from a file. The composer passes it to [`TemplateEngine::render_text`]
        /// when it applies the file.
        source: Option<String>,
    },
    /// A folder, given with the key `dir` of the description. The composer ships the
    /// folder as one folder artifact ([`Artifact::folder`]).
    Folder {
        /// The name of the artifact, which is its key in the description. The compose
        /// template reads the path of the folder as `artifacts.<name>`. The identity of the
        /// folder in the artifact set is `compose:<name>`.
        name: String,
        /// The files of the folder at every depth, each with its path relative to the
        /// folder (with forward slashes and no leading slash) and its content. The files
        /// are in the order in which the folder reader of [`Template::from_data`] returns
        /// them, the lexical order of the paths. [`Template::from_data`] refuses an empty
        /// folder.
        files: Vec<(String, Vec<u8>)>,
    },
}

impl TemplateArtifact {
    /// Returns the name of the artifact, under which the compose template reads its path
    /// (`artifacts.<name>`).
    pub fn name(&self) -> &str {
        match self {
            TemplateArtifact::File { name, .. } | TemplateArtifact::Folder { name, .. } => name,
        }
    }
}

/// The value of the key `accepts` of the description of a compose template, as
/// deserialized: a text, which [`Template::from_data`] accepts only if it is `all`, or a
/// list of piece names.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum AcceptsData {
    All(String),
    Only(Vec<String>),
}

/// The description of a compose template, as deserialized by [`Template::from_data`].
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    name: String,
    output: String,
    engine: String,
    #[serde(default)]
    main: Option<String>,
    accepts: AcceptsData,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    lowering: Vec<String>,
    #[serde(default)]
    reads: Vec<String>,
    #[serde(default)]
    settings: Option<Value>,
    #[serde(default)]
    delimiters: Option<Delimiters>,
    #[serde(default)]
    artifacts: Map<String, Value>,
}

/// One entry of the key `artifacts` of the description of a compose template, as
/// deserialized by [`Template::from_data`].
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ArtifactDescription {
    #[serde(default)]
    file: Option<String>,
    #[serde(default)]
    dir: Option<String>,
    #[serde(default)]
    template: Option<bool>,
    #[serde(default)]
    media_type: Option<String>,
}

/// Returns the extension of the file at the path `file`, whose segments are separated by
/// `/`. The extension is the text after the last `.` of the last segment. If this `.`
/// begins or ends the segment, the file has no extension.
fn extension_of_file(file: &str) -> Option<&str> {
    let last = file.rsplit('/').next().unwrap_or(file);
    match last.rfind('.') {
        Some(dot) if dot > 0 && dot + 1 < last.len() => Some(&last[dot + 1..]),
        _ => None,
    }
}

/// The type of the function with which [`Template::from_data`] reads a file that the
/// description of a compose template lists.
type FileReader<'a> = &'a dyn Fn(&str) -> Result<Option<Vec<u8>>, String>;

/// The type of the function with which [`Template::from_data`] reads a folder that the
/// description of a compose template lists.
type FolderReader<'a> = &'a dyn Fn(&str) -> Result<Option<Vec<(String, Vec<u8>)>>, String>;

/// The type of the function with which [`Template::from_data`] obtains the place of a file
/// that the description of a compose template lists.
type PlaceOf<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Returns the JSON Schema of the settings of the compose template `template`, read from
/// the key `settings` of its description, together with the default value of each
/// setting. Without `settings`, returns an object schema without properties.
///
/// # Errors
///
/// Returns an error message if `settings` has no `properties` object, or if a setting has
/// no `default`.
fn template_settings(template: &str, settings: Option<Value>) -> Result<(Value, Map<String, Value>), String> {
    let Some(settings) = settings else {
        return Ok((serde_json::json!({ "type": "object", "properties": {} }), Map::new()));
    };
    let Some(properties) = settings.get("properties").and_then(Value::as_object) else {
        return Err(format!(
            "Invalid ‘settings’ of the compose template ‘{template}’: it must be a JSON Schema of an object, with \
             ‘properties’ giving each setting's schema"
        ));
    };
    let mut config = Map::new();
    for (key, property) in properties {
        match property.get("default") {
            Some(default) => {
                config.insert(key.clone(), default.clone());
            }
            None => return Err(format!("Missing ‘default’ of the setting ‘{key}’ of the compose template ‘{template}’")),
        }
    }
    Ok((settings, config))
}

/// Returns the artifact `name` of the compose template `template`, from its description
/// `description`, an entry of the key `artifacts`. `engine` is the name of the template
/// engine of the compose template. A file is read with `files`, and its place is obtained
/// with `place`; a folder is read with `folders` ([`template_folder`]).
///
/// # Errors
///
/// Returns an error message in the cases that the errors of [`Template::from_data`] list
/// for a file or a folder.
fn template_artifact(
    template: &str,
    engine: &str,
    name: &str,
    description: Value,
    files: FileReader<'_>,
    folders: FolderReader<'_>,
    place: PlaceOf<'_>,
) -> Result<TemplateArtifact, String> {
    let description: ArtifactDescription = serde_json::from_value(description).map_err(|error| {
        format!("Invalid artifact ‘{name}’ of the compose template ‘{template}’: {error}")
    })?;
    let file = match (&description.file, &description.dir) {
        (Some(_), Some(_)) => {
            return Err(format!(
                "Invalid artifact ‘{name}’ of the compose template ‘{template}’: \
                 ‘file’ and ‘dir’ may not be given together"
            ));
        }
        (None, Some(dir)) => return template_folder(template, name, dir, &description, folders),
        (Some(file), None) => file.as_str(),
        (None, None) => {
            return Err(format!(
                "Missing ‘file’ or ‘dir’ in the artifact ‘{name}’ of the compose template ‘{template}’"
            ));
        }
    };
    let apply = description.template.unwrap_or(false);
    if apply && engine == CONTENT_ONLY {
        return Err(format!(
            "Invalid artifact ‘{name}’ of the compose template ‘{template}’: ‘template’ may not be \
             ‘true’ with the template engine ‘{CONTENT_ONLY}’"
        ));
    }
    let Some(extension) = extension_of_file(file) else {
        return Err(format!(
            "Missing extension in the file name ‘{file}’ of the artifact ‘{name}’ of the \
             compose template ‘{template}’"
        ));
    };
    let media_type = match description.media_type.as_deref().or_else(|| media_type_of(extension)) {
        Some(media_type) => media_type.to_string(),
        None => {
            return Err(format!(
                "Unknown media type of the file ‘{file}’ of the artifact ‘{name}’ of the \
                 compose template ‘{template}’; give it with the key ‘media_type’"
            ));
        }
    };
    let bytes = match files(file) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Err(format!(
                "Missing file ‘{file}’ of the artifact ‘{name}’ of the compose template ‘{template}’"
            ));
        }
        Err(error) => {
            return Err(format!(
                "Failed to read the file ‘{file}’ of the artifact ‘{name}’ of the compose \
                 template ‘{template}’: {error}"
            ));
        }
    };
    if apply && std::str::from_utf8(&bytes).is_err() {
        return Err(format!(
            "Invalid file ‘{file}’ of the artifact ‘{name}’ of the compose template \
             ‘{template}’: a file applied as a template must be text encoded as UTF-8"
        ));
    }
    Ok(TemplateArtifact::File {
        name: name.to_string(),
        extension: extension.to_string(),
        media_type,
        apply,
        bytes,
        source: place(file),
    })
}

/// Returns the folder artifact `name` of the compose template `template`, whose
/// description `description` gives the folder `dir`. The folder is read with `folders`.
///
/// # Errors
///
/// Returns an error message if the description also gives `template` or `media_type`, or
/// if the folder does not exist or contains no file. Returns the error message of
/// `folders` unchanged.
fn template_folder(
    template: &str,
    name: &str,
    dir: &str,
    description: &ArtifactDescription,
    folders: FolderReader<'_>,
) -> Result<TemplateArtifact, String> {
    let given: Vec<&str> = [("template", description.template.is_some()), ("media_type", description.media_type.is_some())]
        .into_iter()
        .filter_map(|(key, given)| given.then_some(key))
        .collect();
    if !given.is_empty() {
        return Err(format!(
            "Invalid artifact ‘{name}’ of the compose template ‘{template}’: \
             ‘{}’ may not be given together with ‘dir’",
            given.join("’ and ‘")
        ));
    }
    match folders(dir)? {
        None => Err(format!("Missing folder ‘{dir}’ of the artifact ‘{name}’ of the compose template ‘{template}’")),
        Some(files) if files.is_empty() => Err(format!(
            "Empty folder ‘{dir}’ of the artifact ‘{name}’ of the compose template \
             ‘{template}’: a shipped folder must contain at least one file"
        )),
        Some(files) => Ok(TemplateArtifact::Folder { name: name.to_string(), files }),
    }
}

impl Template {
    /// Creates a compose template from its description `description`, given as data, such
    /// as the content of the `flmtemplate.yaml` file of a compose template of an extension.
    /// `package` is the name of the package that contains the compose template
    /// ([`Template::package`]). The functions `text`, `files`, `folders`, `place` and `path`
    /// read the files that the description refers to (see below).
    ///
    /// The description is a map with the following keys:
    ///
    /// - `name`: the name of the compose template;
    /// - `output`: the name of the output that the compose template serves;
    /// - `engine`: the name of the template engine of the compose template;
    /// - `main` (optional): the path of the file that contains the text of the compose
    ///   template; without `main`, the text is empty;
    /// - `accepts`: the pieces that the compose template accepts, `all` or a list of piece
    ///   names ([`Accepts`]);
    /// - `requires` (optional): the pieces that the compose template requires, a list of
    ///   piece names;
    /// - `lowering` (optional): the lowering rules that the compose template prefers, a list
    ///   of rule names, most preferred first ([`Template::lowering`]);
    /// - `reads` (optional): the tables that the compose template reads, a list of table
    ///   names ([`Template::reads`]);
    /// - `settings` (optional): the JSON Schema of the compose template's own settings
    ///   ([`Template::settings`]);
    /// - `delimiters` (optional): the delimiters of the language of the compose template
    ///   ([`Delimiters`]); by default, the delimiters of its template engine;
    /// - `artifacts` (optional): a map from a name to each file or folder that the compose
    ///   template ships (see below).
    ///
    /// The schema under `settings` is an object schema whose `properties` are the settings.
    /// Each setting has a `type`, a `description`, a `default` and possibly marks
    /// (`x-flm-marks`, see [`Mark`]). Every setting must have a `default`, and these
    /// defaults make up [`Template::config`]. A text of a default that the schema marks
    /// with [`Mark::Path`] is replaced by the result of `path`, both in [`Template::config`]
    /// and in the schema. Without `settings`, the compose template has an object schema
    /// without properties.
    ///
    /// Each entry of `artifacts` is a map with the following keys ([`TemplateArtifact`]):
    ///
    /// - `file`: the path of the file, which must have an extension;
    /// - `template` (optional, `false` by default): whether the file is applied as a
    ///   template of the same template engine;
    /// - `media_type` (optional): the media type of the file; by default, the media type
    ///   of its extension ([`media_type_of`]).
    ///
    /// An entry can give `dir`, the path of a folder, in place of `file`. The folder is
    /// shipped with all its files, and the entry may not give `template` or `media_type`.
    ///
    /// The functions passed to `from_data` work as follows. Each function receives a path
    /// as the author of the description wrote it. Each function except `place` returns
    /// `Err` with an error message when it fails.
    ///
    /// - `text(path)` returns the text of the file at `path`, or `Ok(None)` if there is no
    ///   such file. It is called once, for `main`.
    /// - `files(path)` returns the content of the file at `path`, or `Ok(None)` if there is
    ///   no such file. It is called once for each file of `artifacts`.
    /// - `folders(path)` returns the files under the folder at `path`, at every depth, in
    ///   the lexical order of their paths, each with its path relative to the folder (with
    ///   forward slashes and no leading slash) and its content. It returns `Ok(None)` if
    ///   there is no such folder. It is called once for each folder of `artifacts`.
    /// - `place(path)` returns the qualified path of the file at `path` (see [Files a
    ///   compose template includes](self#files-a-compose-template-includes)), or `None` if
    ///   the files have no qualified paths. It is called for `main` and for each file of
    ///   `artifacts`, after the file has been read. The result is stored in
    ///   [`Template::source`] and in the field `source` of [`TemplateArtifact::File`].
    /// - `path(written)` returns the path `written`, a text of a default marked with
    ///   [`Mark::Path`], resolved relative to the description, in the form that the reader
    ///   of the setting receives.
    ///
    /// # Examples
    ///
    /// ```
    /// use flm_core::stdlib::features::compose::{Accepts, Template};
    /// use serde_json::json;
    ///
    /// let template = Template::from_data(
    ///     "mine",
    ///     json!({ "name": "page", "output": "html", "engine": "host", "main": "page.html", "accepts": "all" }),
    ///     &|path| Ok((path == "page.html").then(|| String::from("<main>{{ regions.content }}</main>"))),
    ///     &|_| Ok(None),
    ///     &|_| Ok(None),
    ///     &|path| Some(format!("ext+mine:{path}")),
    ///     &|written| Ok(format!("ext+mine:{written}")),
    /// )
    /// .unwrap();
    /// assert_eq!((template.name.as_str(), template.output.as_str()), ("page", "html"));
    /// assert_eq!(template.accepts, Accepts::All);
    /// assert_eq!(template.text, "<main>{{ regions.content }}</main>");
    /// assert_eq!(template.source.as_deref(), Some("ext+mine:page.html"));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an error message in the following cases:
    ///
    /// - the description is not a map, contains an unknown key, lacks one of the keys
    ///   `name`, `output`, `engine` and `accepts`, or has a value of the wrong type;
    /// - `accepts` is a text other than `all`;
    /// - `settings` has no `properties` object, or a setting has no `default`;
    /// - `path` returns an error for a default;
    /// - the file of `main` does not exist, or `text` returns an error;
    /// - an entry of `artifacts` gives both `file` and `dir`, or neither, or gives `dir`
    ///   together with `template` or `media_type`;
    /// - a file of `artifacts` has no extension, has an unknown media type and no
    ///   `media_type`, does not exist, or `files` returns an error;
    /// - a file of `artifacts` is applied as a template, and it is not text encoded as
    ///   UTF-8 or the template engine is `content-only`;
    /// - a folder of `artifacts` does not exist or contains no file, or `folders` returns
    ///   an error. The error message of `folders` is returned unchanged.
    // The readers' types are spelled out, so that their contracts read in the signature.
    #[allow(clippy::type_complexity)]
    pub fn from_data(
        package: &str,
        description: Value,
        text: &dyn Fn(&str) -> Result<Option<String>, String>,
        files: &dyn Fn(&str) -> Result<Option<Vec<u8>>, String>,
        folders: &dyn Fn(&str) -> Result<Option<Vec<(String, Vec<u8>)>>, String>,
        place: &dyn Fn(&str) -> Option<String>,
        path: &dyn Fn(&str) -> Result<String, String>,
    ) -> Result<Template, String> {
        // A description that cannot be read is named by its `name` where it gives one.
        let given_name = description.get("name").and_then(Value::as_str).map(str::to_string);
        let description: Description = serde_json::from_value(description).map_err(|error| match given_name {
            Some(name) => format!("Invalid description of the compose template ‘{name}’: {error}"),
            None => format!("Invalid description of a compose template: {error}"),
        })?;
        let name = description.name.as_str();
        let accepts = match description.accepts {
            AcceptsData::All(all) if all == "all" => Accepts::All,
            AcceptsData::All(other) => {
                return Err(format!(
                    "Invalid value ‘{other}’ of ‘accepts’ in the description of the compose template \
                     ‘{name}’: ‘accepts’ must be ‘all’ or a list of piece names"
                ));
            }
            AcceptsData::Only(names) => Accepts::Only(names.into_iter().map(Name::from).collect()),
        };
        let (template_text, source) = match description.main.as_deref() {
            None => (String::new(), None),
            Some(main) => match text(main) {
                Ok(Some(read)) => (read, place(main)),
                Ok(None) => {
                    return Err(format!(
                        "Missing file ‘{main}’ for the key ‘main’ of the compose template ‘{name}’"
                    ));
                }
                Err(error) => {
                    return Err(format!(
                        "Failed to read the file ‘{main}’ for the key ‘main’ of the compose \
                         template ‘{name}’: {error}"
                    ));
                }
            },
        };
        let (mut settings, mut config) = template_settings(name, description.settings)?;
        rewrite_marked(&settings, Mark::Path, &mut config, &mut |written| path(written))
            .map_err(|detail| format!("{detail} [in the default settings of compose template ‘{name}’]"))?;
        // The schema states each setting's default as the compose template receives it, but
        // for the order of the keys of a map at a node marked `sort-object-keys`, which the
        // composer puts in the order of their names.
        if let Some(properties) = settings.get_mut("properties").and_then(Value::as_object_mut) {
            for (key, property) in properties.iter_mut() {
                if let (Some(default), Some(property)) = (config.get(key), property.as_object_mut()) {
                    property.insert(String::from("default"), default.clone());
                }
            }
        }
        let mut artifacts = Vec::new();
        for (artifact, data) in description.artifacts {
            artifacts.push(template_artifact(name, &description.engine, &artifact, data, files, folders, place)?);
        }
        Ok(Template {
            name: description.name,
            package: String::from(package),
            output: description.output,
            engine: description.engine,
            text: template_text,
            source,
            accepts,
            requires: description.requires.into_iter().map(Name::from).collect(),
            lowering: description.lowering.into_iter().map(RuleName::from).collect(),
            reads: description.reads.into_iter().map(CapName::from).collect(),
            config,
            settings: Some(settings),
            delimiters: description.delimiters,
            artifacts,
        })
    }
}

/// A `PieceValue` is one piece as the composer passes it to the template engine, in
/// [`TemplateContext::pieces`]. A template engine makes the pieces available to the compose
/// template as the map `pieces`, from the name of each piece to the piece (see [What a
/// compose template reads](self#what-a-compose-template-reads)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceValue {
    /// The name of the piece, such as `flm.metadata.title`.
    pub name: String,
    /// The place of the piece in the output: `before-content` or `after-content`.
    pub place: String,
    /// The text of the piece in the output's format. On HTML, the text is wrapped in the
    /// `<div>` element of the piece, whose `id` is [`region_id`] of the name of the piece.
    pub text: String,
    /// The words of the piece: its displayed characters as plain text, for a place where no
    /// markup is allowed, such as the `<title>` element of an HTML page.
    pub words: String,
}

/// A `TemplateContext` contains the values that the composer passes to the template engine
/// when it applies a compose template. A template engine makes these values available to
/// the compose template under the names `regions`, `pieces`, `tables`, `metadata`, `config`
/// and `artifacts` (see [What a compose template
/// reads](self#what-a-compose-template-reads)).
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateContext {
    /// Whether the text that the compose template produces is HTML. In this case, a
    /// template engine escapes for HTML each value that the compose template writes, except
    /// the text of an output region and the text of a piece, which are already HTML.
    ///
    /// `html` is `true` for an output of the HTML backend. For a file that the compose
    /// template ships and applies as a template, `html` is `true` only if the media type of
    /// the file is `text/html`.
    pub html: bool,
    /// The output regions, as pairs of a region name and the text of the region, in the
    /// order of the output regions. On HTML, the text of the content and of each piece is
    /// wrapped in the `<div>` element of the region ([`region_id`]).
    pub regions: Vec<(String, String)>,
    /// The pieces placed during the render, in the order of the output regions.
    pub pieces: Vec<PieceValue>,
    /// The tables that the compose template reads ([`Template::reads`]): a map from the
    /// name of each table to its data form ([`Table::project`]), in the order of the list
    /// of the compose template. A name of the list is not in the map if it is not the name
    /// of a table of the registry, or if it is the name of an external table for which the
    /// host installed no value in the run (see [The tables a compose template
    /// reads](self#the-tables-a-compose-template-reads)).
    pub tables: Map<String, Value>,
    /// The document's metadata, as a JSON map (see [What a compose template
    /// reads](self#what-a-compose-template-reads)). The map is empty if the option type
    /// [`DocMeta`] is not declared in any feature of the registry, for instance when the
    /// feature `metadata` is switched off.
    pub metadata: Value,
    /// The settings of the compose template: its defaults ([`Template::config`]), with the
    /// values given in the render option [`ComposeOptions::template_config`] written over
    /// them key by key.
    pub config: Map<String, Value>,
    /// The path of each file and folder that the compose template ships, as pairs of the
    /// name of the artifact and its path, in the order of the list returned by
    /// [`TemplateEngine::artifacts`]. A path is relative to the location of the output.
    ///
    /// This list is empty when the composer calls [`TemplateEngine::artifacts`], because
    /// the composer obtains the paths only after that call.
    pub artifacts: Vec<(String, String)>,
}

/// A `TemplateEngine` applies compose templates written in one template language, such as
/// a Jinja-like language. It produces the text of an output's entry artifact from a compose
/// template ([`Template`]) and the values of a [`TemplateContext`].
///
/// A feature contributes a template engine to the service slot [`ENGINES_SLOT`]. A compose
/// template refers to its template engine by name ([`Template::engine`]). This module
/// contains the template engine `content-only` ([`ContentOnlyEngine`]).
///
/// When the composer of an output applies a compose template, it calls the methods of the
/// template engine in this order:
///
/// 1. [`artifacts`](Self::artifacts), once, to obtain the files that the compose template
///    ships;
/// 2. [`render_text`](Self::render_text), once for each of these files that is applied as
///    a template;
/// 3. [`render`](Self::render), to obtain the text of the entry artifact. On HTML, the
///    composer calls `render` a second time, with a context in which the content, the
///    pieces and the page's title are empty, to obtain the skeleton of the page
///    ([`ComposedRegions::skeleton`]).
///
/// The composer passes the same [`TemplateShipper`] to every call of one application.
pub trait TemplateEngine: Send + Sync {
    /// Returns the engine's name, by which a compose template refers to it.
    fn name(&self) -> &str;

    /// Applies the compose template `template` to `context`, and returns the result, which
    /// is the text of the entry artifact.
    ///
    /// If the language of the template engine can include other files, the template engine
    /// resolves a path without a root relative to the folder of the place of the text that
    /// contains the path ([`Template::source`]; see [Files a compose template
    /// includes](self#files-a-compose-template-includes)).
    ///
    /// If the language of the template engine can ship files, the template engine ships
    /// each file by calling [`TemplateShipper::ship`] on `shipper`, and writes the returned
    /// path into the result. `shipper` is passed as an `Arc`, so that the template engine
    /// can keep a clone of it, for instance in a function of its template language that
    /// must own the values it uses.
    ///
    /// # Errors
    ///
    /// Returns an error message, for the person who runs the render, if the compose
    /// template cannot be applied: for instance, if its text has a syntax error, or if it
    /// refers to a value that `context` does not contain. The composer reports the message
    /// in the error [`TemplateFailed`].
    fn render(
        &self,
        template: &Template,
        context: &TemplateContext,
        shipper: &Arc<dyn TemplateShipper>,
    ) -> Result<String, String>;

    /// Returns the files and folders that the compose template `template` ships when it is
    /// applied to `context`.
    ///
    /// The composer calls this method once for each application, before the other methods.
    /// It obtains the path of each returned file and folder, and passes the paths to
    /// [`render`](Self::render) and [`render_text`](Self::render_text) in
    /// [`TemplateContext::artifacts`]. When the composer calls this method, these paths are
    /// not known yet, so `context.artifacts` is empty.
    ///
    /// The default implementation returns the files and folders listed in the description
    /// of the compose template ([`Template::artifacts`]). Override this method if the
    /// compose templates of your template engine select their files only when they are
    /// applied. `shipper` is the same [`TemplateShipper`] as in the other calls of the
    /// application; for instance, the template engine can report a warning with it while it
    /// reads a file.
    ///
    /// # Errors
    ///
    /// Returns an error message, for the person who runs the render, if the files cannot be
    /// obtained. The composer reports the message in the error [`TemplateFailed`].
    fn artifacts(
        &self,
        template: &Template,
        context: &TemplateContext,
        shipper: &Arc<dyn TemplateShipper>,
    ) -> Result<Vec<TemplateArtifact>, String> {
        let _ = (context, shipper);
        Ok(template.artifacts.clone())
    }

    /// Applies the text `text`, written in the language of this template engine, to
    /// `context`, and returns the result. `template` is the compose template that ships the
    /// file of `text`. The template engine applies `text` as if it were the text of
    /// `template`, for instance with the same delimiters ([`Template::delimiters`]).
    ///
    /// `place` is the place of `text`: the qualified path of the file that contains `text`
    /// (see [Files a compose template
    /// includes](self#files-a-compose-template-includes)), or `None` if `text` was not read
    /// from a file.
    ///
    /// The composer calls this method for each file that the compose template ships and
    /// applies as a template ([`TemplateArtifact::File`] with `apply` set to `true`), with
    /// the field `source` of the file as `place`. The template engine ships files and
    /// reports warnings with `shipper` as in [`render`](Self::render).
    ///
    /// The default implementation calls [`render`](Self::render) with a copy of `template`
    /// whose text is `text` and whose place is `place`. It suits a template engine that
    /// applies the text of the compose template ([`Template::text`]).
    ///
    /// # Errors
    ///
    /// Returns an error message in the same cases as [`render`](Self::render).
    fn render_text(
        &self,
        template: &Template,
        text: &str,
        place: Option<&str>,
        context: &TemplateContext,
        shipper: &Arc<dyn TemplateShipper>,
    ) -> Result<String, String> {
        let source = place.map(str::to_string);
        self.render(&Template { text: text.to_string(), source, ..template.clone() }, context, shipper)
    }
}

// --- the settings --------------------------------------------------------------------------

/// A `TemplateChoice` gives the name of the compose template of each output. It is the
/// value of the setting `template` of the feature `compose` ([`ComposeOptions::template`]).
///
/// In the settings, a `TemplateChoice` is written either as one name, as in `simple`, or as
/// a map from the name of an output to the name of a compose template, as in
/// `{html: simple, latex-rendered: article}`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum TemplateChoice {
    /// The name of the compose template of every output.
    Name(String),
    /// A map from the name of an output to the name of its compose template. An output that
    /// is not in the map uses the compose template [`DEFAULT_TEMPLATE`].
    ByOutput(BTreeMap<String, String>),
}

impl TemplateChoice {
    /// Returns the name of the compose template chosen for the output `output`.
    pub fn for_output(&self, output: &str) -> &str {
        match self {
            TemplateChoice::Name(name) => name,
            TemplateChoice::ByOutput(names) => {
                names.get(output).map(String::as_str).unwrap_or(DEFAULT_TEMPLATE)
            }
        }
    }
}

/// `ComposeOptions` contains the render options of the feature `compose`: the compose
/// template of each output (`template`), and the settings of each compose template
/// (`template_config`).
///
/// `ComposeOptions` is an option type bound to the render request ([`Bind::Render`]; see
/// [`crate::model::options`]). A host combines its value from its sources of settings (see
/// [The settings of a compose template](self#the-settings-of-a-compose-template)).
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::features::compose::{ComposeOptions, DEFAULT_TEMPLATE};
///
/// assert_eq!(ComposeOptions::default().template.for_output("html"), DEFAULT_TEMPLATE);
/// ```
#[derive(Debug, Clone, PartialEq, serde::Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ComposeOptions {
    /// The name of the compose template of each output. The default is a map with no entry,
    /// which gives every output the compose template [`DEFAULT_TEMPLATE`] (`none`).
    pub template: TemplateChoice,
    /// The settings of the compose templates, by output and by compose template, as in
    /// `{latex-rendered: {simple: {documentclass: report}}}`. The keys of the outer map are
    /// the names of outputs, and the keys of each inner map are the names of compose
    /// templates. The default is an empty map.
    ///
    /// The composer writes the settings given here over the defaults of the compose
    /// template ([`Template::config`]), key by key. Two compose templates with the same
    /// name for two outputs are different compose templates, so their settings are given
    /// separately. The composer of an output reads only the settings of the compose
    /// template that it applies. Use [`config_for`](Self::config_for) to obtain the
    /// settings of one compose template.
    pub template_config: BTreeMap<String, BTreeMap<String, Map<String, Value>>>,
}

impl ComposeOptions {
    /// Returns the settings that [`template_config`](Self::template_config) gives for the
    /// compose template `template` of the output `output`, if it gives any.
    pub fn config_for(&self, output: &str, template: &str) -> Option<&Map<String, Value>> {
        self.template_config.get(output)?.get(template)
    }
}

impl Default for ComposeOptions {
    fn default() -> ComposeOptions {
        ComposeOptions {
            template: TemplateChoice::ByOutput(BTreeMap::new()),
            template_config: BTreeMap::new(),
        }
    }
}

// An option type is part of a plan's key, so it hashes, and two values it holds equal hash
// equal: the settings of a template are data, whose maps are equal whatever the order of
// their entries, so they are hashed with every map's entries in the order of their keys.
impl Hash for ComposeOptions {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.template.hash(state);
        for (output, templates) in &self.template_config {
            output.hash(state);
            for (name, config) in templates {
                name.hash(state);
                hash_value(&Value::Object(config.clone()), state);
            }
        }
    }
}

/// Returns the settings declaration of the feature `compose`. Its keys are the fields of
/// [`ComposeOptions`], set per render request.
///
/// A host combines the maps that the sources of settings contain for `template` output by
/// output, while one name replaces the values of the lower sources
/// ([`Mark::MergeObjectKeyValues`]).
///
/// A host combines the sources of settings key by key at each of the three levels of
/// `template_config`: the outputs, the compose templates of an output, and the settings of
/// a compose template. When a source gives one setting of a compose template, the values
/// that lower sources give for its other settings therefore remain in effect. These levels
/// are not declared as collections ([`collection`](SettingsDecl::collection)), in which an
/// entry written `false` is removed, because a setting of a compose template can have the
/// value `false`.
///
/// The schema of the settings of each compose template is declared in the feature that
/// contributes the compose template, as the entry `template_config.OUTPUT.NAME`
/// ([`declare_settings`]).
fn settings() -> SettingsDecl {
    SettingsDecl::new(FEATURE)
        .options::<ComposeOptions>(
            Bind::Render,
            "The compose template used for each output (`template`), and the settings of each \
             compose template (`template_config`). `template` is the name of a compose template \
             for every output, or a map from the name of an output to the name of its compose \
             template; an output without a name uses the compose template `none`. \
             `template_config` is a map from the name of an output to a map from the name of a \
             compose template to its settings. Set per render request.",
        )
        .merge_entries("template", no_entries)
        .merge_entries("template_config", no_entries)
        .merge_entries("template_config.*", no_entries)
        .merge_entries("template_config.*.*", no_entries)
        .open_entries("template_config.*.*")
}

/// Declares the settings of the compose templates `templates` in the settings declaration
/// `decl`, and returns the declaration. Call this function in the feature that contributes
/// these compose templates, when you build its settings declaration
/// ([`FlmFeature::settings`]).
///
/// For each compose template that has a settings schema ([`Template::settings`]), the
/// schema is declared as the entry `template_config.OUTPUT.NAME` of the settings of the
/// feature `compose` ([`declare_template_settings`]). A compose template without a schema
/// is skipped.
///
/// # Errors
///
/// Returns a [`SettingsError`] of the kind [`SettingsErrorKind::InvalidDeclaration`], at
/// the path `compose.template_config.OUTPUT.NAME`, if two compose templates with a schema
/// have the same name and the same output. Also returns the errors of
/// [`declare_template_settings`].
pub fn declare_settings(mut decl: SettingsDecl, templates: &[Template]) -> Result<SettingsDecl, SettingsError> {
    for (index, template) in templates.iter().enumerate() {
        let Some(schema) = &template.settings else { continue };
        let path = format!("template_config.{}.{}", template.output, template.name);
        let earlier = templates[..index].iter().any(|other| {
            other.settings.is_some() && other.output == template.output && other.name == template.name
        });
        if earlier {
            return Err(SettingsError {
                path: format!("{FEATURE}.{path}"),
                kind: SettingsErrorKind::InvalidDeclaration,
                detail: format!(
                    "Duplicate compose template ‘{}’ for the output ‘{}’ in the package ‘{}’",
                    template.name, template.output, template.package
                ),
            });
        }
        decl = declare_template_settings(decl, &template.output, &template.name, schema.clone())?;
    }
    Ok(decl)
}

/// Declares `schema`, the JSON Schema of the settings of the compose template `name` of
/// the output `output`, in the settings declaration `decl`, and returns the declaration.
/// The schema is declared as the entry `template_config.OUTPUT.NAME` of the settings of the
/// feature `compose` ([`SettingsDecl::entry_data`]).
///
/// The label of the entry, which the messages about the entry use, is `compose template
/// ‘NAME’ for the output ‘OUTPUT’`. If `schema` has no `description`, the function adds a
/// description that gives the name and the output of the compose template.
///
/// [`declare_settings`] calls this function for each compose template of a list. Call
/// `declare_template_settings` directly if you know the name, the output and the settings
/// schema of a compose template before its [`Template`] value exists.
///
/// # Errors
///
/// Returns the [`SettingsError`] of [`SettingsDecl::entry_data`] if the entry cannot be
/// declared, for instance if `decl` already contains this entry or if `schema` has no
/// `properties` map.
pub fn declare_template_settings(
    decl: SettingsDecl,
    output: &str,
    name: &str,
    mut schema: Value,
) -> Result<SettingsDecl, SettingsError> {
    if let Value::Object(object) = &mut schema {
        if !object.contains_key("description") {
            let described = format!("The settings of the compose template ‘{name}’ of the output ‘{output}’.");
            let mut with = Map::new();
            with.insert(String::from("description"), Value::from(described));
            with.extend(std::mem::take(object));
            *object = with;
        }
    }
    let path = format!("template_config.{output}.{name}");
    let label = format!("compose template ‘{name}’ for the output ‘{output}’");
    decl.entry_data(FEATURE, path, label, schema)
}

/// Returns an empty map: neither `template` nor a level of `template_config` has default
/// entries.
fn no_entries() -> Result<Value, String> {
    Ok(Value::Object(Map::new()))
}

// --- choosing a template -----------------------------------------------------------------------

/// Returns the compose template selected for the output `output` with the render options
/// `options`, among the compose templates contributed to [`TEMPLATES_SLOT`] in `registry`.
///
/// The returned compose template has the name given in `options` for `output`
/// ([`TemplateChoice::for_output`]), and serves `output` ([`Template::output`]). A host
/// calls this function when it prepares the plan of an output, and passes the result to
/// [`select_pieces`] and [`check_and_prefer_rules`] (see [Using the feature in a
/// host](self#using-the-feature-in-a-host)).
///
/// # Errors
///
/// Returns an error message if no compose template of that name serves `output`, or if
/// several do. The message about a missing compose template lists the names of the
/// compose templates that serve `output`.
pub fn chosen_template<'r>(
    registry: &'r FlmRegistry,
    options: &ComposeOptions,
    output: &str,
) -> Result<&'r Template, String> {
    let name = options.template.for_output(output);
    let mut matching = registry
        .services()
        .services_named::<Template>(TEMPLATES_SLOT)
        .filter(|template| template.name == name && template.output == output);
    let first = matching.next();
    if let Some(template) = first {
        let others: Vec<&Template> = matching.collect();
        if !others.is_empty() {
            // Each package that ships one, with how many it ships.
            let mut packages: Vec<(&str, usize)> = Vec::new();
            for template in std::iter::once(template).chain(others) {
                match packages.iter_mut().find(|(package, _)| *package == template.package) {
                    Some((_, count)) => *count += 1,
                    None => packages.push((template.package.as_str(), 1)),
                }
            }
            let shipped: Vec<String> =
                packages.iter().map(|(package, count)| format!("{count} in the package ‘{package}’")).collect();
            return Err(format!(
                "Duplicate compose template ‘{name}’ for the output ‘{output}’ ({})",
                shipped.join(", ")
            ));
        }
    }
    first.ok_or_else(|| {
            let known: Vec<&str> = registry
                .services()
                .services_named::<Template>(TEMPLATES_SLOT)
                .filter(|template| template.output == output)
                .map(|template| template.name.as_str())
                .collect();
            if known.is_empty() {
                format!(
                    "Missing compose template ‘{name}’ for the output ‘{output}’ (no package \
                     in use contains a compose template for this output)"
                )
            } else {
                format!(
                    "Missing compose template ‘{name}’ for the output ‘{output}’ (the compose \
                     templates for this output are ‘{}’)",
                    known.join("’, ‘")
                )
            }
        })
}

/// Returns the names of the pieces declared in `registry` that the compose template
/// `template` accepts ([`Template::accepts`]), in the order of their declarations.
///
/// A name listed in [`Accepts::Only`] that is not the name of a declared piece is left
/// out. [`select_pieces`] uses this list as the selection of pieces of a backend
/// ([`PiecesRenderOptions::backends`]).
pub fn accepted_pieces(registry: &FlmRegistry, template: &Template) -> Vec<Name> {
    core_pieces::declared_pieces(registry)
        .filter(|decl| match &template.accepts {
            Accepts::All => true,
            Accepts::Only(names) => names.contains(&decl.name),
        })
        .map(|decl| decl.name.clone())
        .collect()
}

/// Updates the render options `pieces` from the pieces that the compose template `template`
/// accepts and requires, for a render of the output `output`. A host calls this function
/// when it prepares the plan of an output that a composer serves (see [Using the feature
/// in a host](self#using-the-feature-in-a-host)).
///
/// The function makes two changes to `pieces`:
///
/// - It sets the selection of pieces of the backend of `output` to the pieces that
///   `template` accepts ([`accepted_pieces`], [`PiecesRenderOptions::backends`]). The
///   other pieces are then not placed, and those that are values are not built.
/// - It adds the pieces that `template` requires ([`Template::requires`]) to
///   [`PiecesRenderOptions::include`], so that these pieces are selected even if they are
///   not placed by default. The backend of `output` places a required piece only if
///   `template` also accepts it; the composer reports each required piece that `template`
///   does not accept as [`RequiredPieceNotAccepted`].
///
/// The selection of pieces is stored by backend. If you call this function for two outputs
/// of the same backend, the second call replaces the selection of the first.
pub fn select_pieces(
    registry: &FlmRegistry,
    template: &Template,
    output: &RegionsOutput,
    pieces: &mut PiecesRenderOptions,
) {
    pieces.backends.insert(
        output.backend.clone(),
        accepted_pieces(registry, template).into_iter().collect(),
    );
    pieces.include.extend(template.requires.iter().cloned());
}

/// The error that is returned when a compose template requires a piece or prefers a lowering
/// rule that no feature of the registry declares.
///
/// Returned by [`check_names`] and [`check_and_prefer_rules`]. A piece is declared by a
/// contribution to the service slot `flm.pieces`
/// ([`declared_pieces`](crate::stdlib::backends::pieces::declared_pieces)), and a lowering
/// rule by its registration ([`FlmRegistry::rules`]).
///
/// The message of the error gives the name, the key and the compose template, in the form of
/// the messages of the composer ([`TemplateFailed`]). For instance: `Missing piece ‘flm.toc’
/// for the key ‘requires’: no feature in use declares this piece [in compose template
/// ‘blogpost’ for output ‘html’]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndeclaredName {
    /// The name of the compose template.
    pub template: String,
    /// The name of the output that the compose template serves.
    pub output: String,
    /// The key of the description that lists the name.
    pub key: NameKey,
    /// The name, as the compose template lists it.
    pub name: Name,
}

/// A `NameKey` is a key of the description of a compose template under which each name must
/// be declared in the registry ([`UndeclaredName::key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NameKey {
    /// The key `requires`, which lists pieces ([`Template::requires`]).
    Requires,
    /// The key `lowering`, which lists lowering rules ([`Template::lowering`]).
    Lowering,
}

impl UndeclaredName {
    fn new(template: &Template, key: NameKey, name: &Name) -> UndeclaredName {
        UndeclaredName { template: template.name.clone(), output: template.output.clone(), key, name: name.clone() }
    }

    /// Returns the part of the message that states the problem, without the names of the
    /// compose template and of the output.
    fn detail(&self) -> String {
        let UndeclaredName { key, name, .. } = self;
        match key {
            NameKey::Requires => {
                format!("Missing piece ‘{name}’ for the key ‘requires’: no feature in use declares this piece")
            }
            NameKey::Lowering => {
                format!("Missing lowering rule ‘{name}’ for the key ‘lowering’: no feature in use declares this rule")
            }
        }
    }
}

impl fmt::Display for UndeclaredName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} [in compose template ‘{}’ for output ‘{}’]", self.detail(), self.template, self.output)
    }
}

impl std::error::Error for UndeclaredName {}

/// Checks the names that the compose template `template` lists under the keys `requires` and
/// `lowering` of its description against the registry `registry`.
///
/// Each name of [`Template::requires`] must be the name of a piece that a feature of
/// `registry` declares, and each name of [`Template::lowering`] must be the name of a
/// lowering rule of `registry`. The names under `accepts` and `reads` are not checked,
/// because a compose template may list names there that no feature declares (see [Names that
/// no feature declares](self#names-that-no-feature-declares)).
///
/// A host that prepares a plan calls [`check_and_prefer_rules`], which makes this check.
///
/// # Errors
///
/// Returns the first name that is not declared, first among those of
/// [`Template::requires`], then among those of [`Template::lowering`].
pub fn check_names(registry: &FlmRegistry, template: &Template) -> Result<(), UndeclaredName> {
    check_required_pieces(registry, template)?;
    match template.lowering.iter().find(|rule| registry.rule_idx(rule).is_none()) {
        Some(rule) => Err(UndeclaredName::new(template, NameKey::Lowering, rule)),
        None => Ok(()),
    }
}

/// Checks the pieces that the compose template `template` requires, as [`check_names`] does.
fn check_required_pieces(registry: &FlmRegistry, template: &Template) -> Result<(), UndeclaredName> {
    match template.requires.iter().find(|piece| declared_piece(registry, piece).is_none()) {
        Some(piece) => Err(UndeclaredName::new(template, NameKey::Requires, piece)),
        None => Ok(()),
    }
}

/// Returns the declaration of the piece `name` in `registry`, or `None` if no feature
/// declares a piece of this name.
fn declared_piece<'r>(registry: &'r FlmRegistry, name: &Name) -> Option<&'r PieceDecl> {
    core_pieces::declared_pieces(registry).find(|decl| &decl.name == name)
}

/// Checks the names that the compose template `template` lists ([`check_names`]), then adds
/// the lowering rules that it prefers ([`Template::lowering`]) to the plan request `request`,
/// for a render of the output `output`. A host calls this function when it prepares the plan
/// of an output that a composer serves (see [Using the feature in a
/// host](self#using-the-feature-in-a-host)). `registry` is the registry for which the plan is
/// built.
///
/// The rules are added to the lowering rules that `request` prefers on the backend of
/// `output` ([`PlanRequest::lowering`](PlanRequest#structfield.lowering)), after the rules
/// already listed there. For each element, the first rule of the list that can write the
/// element is selected. Call this function when `request` already contains the preferences
/// of the workflow and of the caller, which then take precedence over those of the compose
/// template. This is the case for a plan request that
/// [`workflow_request`](crate::core::plan::workflow_request) returns.
///
/// If you call this function for two outputs of the same backend, the rules of the second
/// call are added after those of the first, and the list applies to both outputs.
///
/// # Errors
///
/// Returns an error if `template` requires a piece or prefers a lowering rule that no feature
/// of `registry` declares ([`check_names`]). `request` is then unchanged.
pub fn check_and_prefer_rules(
    registry: &FlmRegistry,
    template: &Template,
    output: &RegionsOutput,
    request: &mut PlanRequest,
) -> Result<(), UndeclaredName> {
    check_names(registry, template)?;
    let selection = request.lowering.entry(output.backend.clone()).or_default();
    selection.prefer.extend(template.lowering.iter().cloned());
    Ok(())
}

// --- the composer's table on HTML ----------------------------------------------------------

/// A `ComposedKind` is the kind of the text of an entry of the table [`HTML_REGIONS`]
/// ([`ComposedRegion::kind`]): HTML or plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComposedKind {
    /// HTML: the content of the `<div>` element whose `id` is the identifier of the entry
    /// ([`ComposedRegion::id`]). The entries of the content and of the pieces have this
    /// kind.
    Html,
    /// Plain text: the words of the page's title (the output region
    /// [`title`](region::TITLE)), which the page contains in its `<title>` element. Only
    /// the entry of the page's title has this kind.
    Words,
}

/// A `ComposedRegion` is one entry of the table [`HTML_REGIONS`]: the text of one output
/// region of an HTML page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComposedRegion {
    /// The identifier of the entry: [`region_id`] of the name of the region, such as
    /// `flm-region-content`. For an entry of the kind [`ComposedKind::Html`], it is the
    /// `id` of the `<div>` element of the region in the page.
    pub id: String,
    /// The name of the output region, such as `content` or `flm.metadata.title`.
    pub name: String,
    /// The kind of [`text`](Self::text): HTML or plain text.
    pub kind: ComposedKind,
    /// The text of the region. For an entry of the kind [`ComposedKind::Html`], it is the
    /// HTML inside the `<div>` element of the region. For an entry of the kind
    /// [`ComposedKind::Words`], it is the plain text of the page's title.
    pub text: String,
}

/// `ComposedRegions` is the value of the table [`HTML_REGIONS`], which the composer of an
/// HTML output writes. The table contains the page in two parts: one entry for the
/// content, for each piece and for the page's title, and the rest of the page, called the
/// *skeleton* (see the [module
/// documentation](self#on-html-one-element-per-region-and-the-composers-table)).
///
/// The entries and the skeleton together make up the whole page. Therefore, if the pages
/// of two builds differ, then their skeletons differ or one of their entries differs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ComposedRegions {
    /// The skeleton: the page in which the `<div>` elements of the content and of the
    /// pieces are empty, and in which the page's title is empty. The rest is as in the
    /// page, such as the stylesheets, the scripts, the markup of the compose template, and
    /// the words of each piece.
    pub skeleton: String,
    /// The entries of the content, of each piece and of the page's title, in the order of
    /// the output regions.
    pub regions: Vec<ComposedRegion>,
}

impl ComposedRegions {
    /// Returns the region with the identifier `id`, if there is one.
    pub fn get(&self, id: &str) -> Option<&ComposedRegion> {
        self.regions.iter().find(|region| region.id == id)
    }
}

impl Table for ComposedRegions {
    /// Replaces the value of the table with `piece`: of two table pieces, the later one is
    /// kept.
    fn absorb(&mut self, piece: ComposedRegions) {
        *self = piece;
    }

    /// Serializes the table as a map with the keys `skeleton` and `regions`. `regions` is a
    /// list with one map for each entry, with the keys `id`, `name`, `kind` (`html` or
    /// `words`) and `text`.
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        let regions = self
            .regions
            .iter()
            .map(|region| {
                SerialValue::Map(vec![
                    (String::from("id"), SerialValue::Str(region.id.clone())),
                    (String::from("name"), SerialValue::Str(region.name.clone())),
                    (
                        String::from("kind"),
                        SerialValue::Str(String::from(match region.kind {
                            ComposedKind::Html => "html",
                            ComposedKind::Words => "words",
                        })),
                    ),
                    (String::from("text"), SerialValue::Str(region.text.clone())),
                ])
            })
            .collect();
        SerialValue::Map(vec![
            (String::from("skeleton"), SerialValue::Str(self.skeleton.clone())),
            (String::from("regions"), SerialValue::List(regions)),
        ])
    }

    fn piece_class(&self) -> PieceClass {
        PieceClass::DocumentFact
    }
}

// --- the feature ---------------------------------------------------------------------------

/// `ComposeFeature` is the feature `compose`, which assembles the entry artifact of each
/// output through a compose template (see the [module documentation](self)).
///
/// The feature `compose` provides the service slots [`ENGINES_SLOT`] and [`TEMPLATES_SLOT`]
/// and the table [`HTML_REGIONS`]. It contributes the template engine `content-only`
/// ([`ContentOnlyEngine`]), and registers a composer for each output that is made of output
/// regions. It also contributes one compose template named `none` for each of the outputs
/// `html`, `text`, `latex-recomposed` and `latex-rendered`, applied by `content-only`
/// ([`none_templates`]). The package of these compose templates ([`Template::package`]) is
/// the name given to [`ComposeFeature::new`].
///
/// The feature `compose` is not among the standard features that
/// [`stdlib::add_features`](crate::stdlib::add_features) adds. A host that assembles its
/// outputs through compose templates adds `ComposeFeature` to its registry.
#[derive(Debug, Clone)]
pub struct ComposeFeature {
    /// The name of the package that contains the feature, which the compose templates
    /// `none` have as their package.
    package: String,
}

impl ComposeFeature {
    /// Returns the feature `compose` for the package `package`.
    ///
    /// `package` is the name of the package to which the caller adds the feature, as it
    /// appears in messages. The compose templates `none` that the feature contributes have
    /// this name as their package ([`Template::package`]). A program that adds the feature
    /// to a registry directly gives the name that its messages are to show for these
    /// compose templates.
    pub fn new(package: &str) -> ComposeFeature {
        ComposeFeature { package: package.to_string() }
    }
}

/// Returns the compose templates that the feature `compose` contributes: one named `none`
/// for each of the outputs `html`, `text`, `latex-recomposed` and `latex-rendered`, in
/// this order, with the package `package` ([`Template::package`]).
///
/// The template engine `content-only` ([`ContentOnlyEngine`]) applies them. They write the
/// document's content and the pieces placed before and after it, with nothing around them.
/// They accept every piece ([`Accepts::All`]), have no settings and ship no file.
///
/// A program can call this function to list these compose templates without building a
/// registry, for instance in its help.
pub fn none_templates(package: &str) -> [Template; 4] {
    [html::OUTPUT, text::BACKEND, latex_recomposed::BACKEND, latex_rendered::OUTPUT].map(|output| Template {
        name: String::from("none"),
        package: package.to_string(),
        output: output.to_string(),
        engine: String::from(CONTENT_ONLY),
        text: String::new(),
        source: None,
        accepts: Accepts::All,
        requires: Vec::new(),
        lowering: Vec::new(),
        reads: Vec::new(),
        config: Map::new(),
        settings: None,
        delimiters: None,
        artifacts: Vec::new(),
    })
}

impl FlmFeature for ComposeFeature {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(FEATURE, "Templates").docs(
            "The `compose` feature assembles the entry artifact of each output, such as the HTML \
             page, through a compose template. A compose template is a text with named places \
             for the document's content and for the other parts of the output. The feature \
             provides the service slots `flm.compose.engines` and `flm.compose.templates`, to \
             which features contribute template engines and compose templates. The compose \
             template of each output is selected with the `template` setting of this feature.",
        )
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(settings())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        b.service_slot::<dyn TemplateEngine>(
            ENGINES_SLOT,
            Arity::OrderedMany,
            "The template engines. A compose template refers to its template engine by name.",
        )?;
        b.service_slot::<Template>(
            TEMPLATES_SLOT,
            Arity::OrderedMany,
            "The compose templates. Each compose template has a name and serves one output.",
        )?;
        b.contribute_to::<dyn TemplateEngine>(ENGINES_SLOT, Arc::new(ContentOnlyEngine))?;
        for template in none_templates(&self.package) {
            b.contribute_to::<Template>(TEMPLATES_SLOT, Arc::new(template))?;
        }
        b.table(
            HTML_REGIONS,
            "The page of an HTML output in two parts: the text of the content, of each piece and \
             of the page's title, and the rest of the page.",
        )?;
        b.finalizer(Arc::new(RegisterStages))
    }
}

/// `RegisterStages` is the finalizer of the feature `compose` ([`Finalizer`]). It registers
/// a composer ([`ComposeStage`]) for each regions output contributed to [`REGIONS_SLOT`]. A
/// finalizer runs after every feature of the registry has registered, so the contributions
/// of all features to [`REGIONS_SLOT`] are known at that point.
struct RegisterStages;

impl Finalizer for RegisterStages {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let outputs: Vec<RegionsOutput> = b
            .services()
            .map(|services| services.services_named::<RegionsOutput>(REGIONS_SLOT).cloned().collect())
            .unwrap_or_default();
        for output in outputs {
            b.stage(Arc::new(ComposeStage { output }))?;
        }
        Ok(())
    }
}

// --- the stage -----------------------------------------------------------------------------

/// `ComposeStage` is the composer of one output: the stage `flm.compose.<output>`
/// ([`stage_name`]), which assembles the entry artifact of the output through the chosen
/// compose template (see [The composer of an output](self#the-composer-of-an-output)).
struct ComposeStage {
    output: RegionsOutput,
}

/// Returns an empty span whose origin is the stage `stage`. The composer reports its
/// diagnostics at such a span, because they concern no location in the document.
fn nowhere(stage: &str) -> FlmSpan {
    let source = Arc::new(Source::new("").with_origin(FlmOrigin::synthetic(stage)));
    SourceSpan::new(&source, 0..0)
}

impl ComposeStage {
    fn regions_table(&self) -> TableHandle<Regions> {
        self.output.regions.clone()
    }

    fn document_table(&self) -> TableHandle<ArtifactSet> {
        TableHandle::new(self.output.document.clone())
    }

    /// Returns whether the composer writes the table `table`, according to its declaration
    /// ([`decl`](Stage::decl)).
    fn writes(&self, table: &TableEntry) -> bool {
        self.decl().writes.iter().any(|written| written.name == table.def.name)
    }

    fn fail(&self, out: &mut StageOut<'_>, template: Option<&str>, detail: impl ToString) {
        out.diags.push(Diagnostic::error(
            TemplateFailed {
                template: template.map(String::from),
                output: self.output.output.to_string(),
                detail: detail.to_string(),
            },
            nowhere(&stage_name(self.output.output.as_str())),
        ));
    }
}

impl Stage for ComposeStage {
    fn decl(&self) -> StageDecl {
        let mut decl =
            StageDecl::new(stage_name(self.output.output.as_str()), Effect::Compute, Scope::Document)
                .writes(self.document_table());
        if self.output.capability != self.output.document {
            decl = decl.provides(self.output.capability.clone());
        }
        if is_html(&self.output) {
            decl = decl.writes(HTML_REGIONS);
        }
        decl.docs(format!(
            "Assembles the entry artifact of the output `{}` from its output regions with the \
             chosen compose template.",
            self.output.output
        ))
    }

    fn needs(&self, cx: &PlanCx<'_>) -> Needs {
        let mut needs = Needs::new().reads(self.regions_table()).option::<ComposeOptions>();
        for artifacts in &self.output.artifacts {
            needs = needs.reads_opt(artifacts.clone());
        }
        // The metadata is read where a feature of the registry declares it.
        if cx.registry().option_decl(&OptionKey::of::<DocMeta>()).is_some() {
            needs = needs.option::<DocMeta>();
        }
        // A required piece that is a value is read, so that a plan in which nobody
        // provides it fails. A required piece that is a tree of the document needs only
        // its declaration: the `pieces` feature adds its tree to every document. A name
        // that is not the name of a piece adds no read, because plan building asks every
        // stage for its needs, also a stage that the plan does not contain; the composer
        // reports such a name when it runs.
        let default = ComposeOptions::default();
        let options = cx.render_option::<ComposeOptions>().unwrap_or(&default);
        if let Ok(template) = chosen_template(cx.registry(), options, self.output.output.as_str()) {
            for name in &template.requires {
                if let Some(table) = declared_piece(cx.registry(), name).and_then(PieceDecl::table) {
                    needs = needs.reads(table.clone());
                }
            }
            // A stage may not read a table that it writes. The composer reports such a name
            // of the list when it runs, with the name of the compose template.
            for entry in tables_read(cx.registry(), template).filter(|entry| !self.writes(entry)) {
                // No stage writes an external table, and the caller of the run may install
                // no value for it: a required read would then fail the run.
                let reads = if entry.external { &mut needs.reads_opt } else { &mut needs.reads };
                reads.push(entry.def.table_ref());
            }
        }
        needs
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let options = match cx.option::<ComposeOptions>() {
            Ok(options) => options,
            Err(error) => return self.fail(out, None, error),
        };
        let name = options.template.for_output(self.output.output.as_str());
        let template = match chosen_template(cx.registry(), options, self.output.output.as_str()) {
            Ok(template) => template,
            Err(detail) => return self.fail(out, Some(name), detail),
        };
        // The caller may have built the plan without the check of the names.
        if let Err(undeclared) = check_required_pieces(cx.registry(), template) {
            return self.fail(out, Some(name), undeclared.detail());
        }
        // A required piece that the compose template does not accept is not placed.
        if let Accepts::Only(accepted) = &template.accepts {
            for piece in template.requires.iter().filter(|piece| !accepted.contains(piece)) {
                out.diags.push(Diagnostic::warning(
                    RequiredPieceNotAccepted {
                        template: name.to_string(),
                        output: self.output.output.to_string(),
                        piece: piece.to_string(),
                    },
                    nowhere(&stage_name(self.output.output.as_str())),
                ));
            }
        }
        let Some(engine) = cx
            .registry()
            .services()
            .services_by_precedence_named::<dyn TemplateEngine>(ENGINES_SLOT)
            .find(|engine| engine.name() == template.engine)
        else {
            return self.fail(out, Some(name), format!("Missing template engine ‘{}’", template.engine));
        };
        let regions = match cx.get(&self.regions_table()) {
            Ok(Some(regions)) => regions,
            Ok(None) => return,
            Err(error) => return self.fail(out, Some(name), error),
        };
        let mut beside = Vec::new();
        for artifacts in &self.output.artifacts {
            match cx.get(artifacts) {
                Ok(set) => beside.extend(set),
                Err(error) => return self.fail(out, Some(name), error),
            }
        }
        let tables = match table_values(self, cx, template) {
            Ok(tables) => tables,
            Err(detail) => return self.fail(out, Some(name), detail),
        };
        // The metadata is read where a feature of the registry declares it, as the plan
        // does; a failed read is reported as the stage's other failed reads are.
        let metadata = if cx.registry().option_decl(&OptionKey::of::<DocMeta>()).is_some() {
            match cx.option::<DocMeta>() {
                Ok(meta) => template_value(meta),
                Err(error) => return self.fail(out, Some(name), error),
            }
        } else {
            Value::Object(Map::new())
        };
        // The defaults, in the order of their names at each map that the schema marks so,
        // as the settings combined from the sources are.
        let mut config = template.config.clone();
        if let Some(schema) = &template.settings {
            sort_marked(schema, &mut config);
        }
        if let Some(given) = options.config_for(&template.output, &template.name) {
            for (key, value) in given {
                config.insert(key.clone(), value.clone());
            }
        }
        let mut context = context(&self.output, regions, tables, metadata, config, Vec::new());
        let namer = cx.services_all().shared_service_named::<dyn ArtifactNamer>(NAMER_SLOT).cloned();
        let scope = NamingScope::of(cx.registry(), cx.plan().demands());
        let shipper = Arc::new(Shipper { namer, scope, shipped: Mutex::new(Vec::new()), warnings: Mutex::new(Vec::new()) });
        let handle: Arc<dyn TemplateShipper> = shipper.clone();
        // The warnings of the template engine are reported whether the application
        // succeeds or fails.
        'applied: {
            // The files the compose template ships, as its template engine answers them for
            // this context, which holds no path yet; then their paths, from the naming of
            // files, which the compose template reads.
            let artifacts = match engine.artifacts(template, &context, &handle) {
                Ok(artifacts) => artifacts,
                Err(detail) => break 'applied self.fail(out, Some(name), detail),
            };
            let mut paths = Vec::new();
            if !artifacts.is_empty() {
                let Some(namer) = &shipper.namer else {
                    let names: Vec<&str> = artifacts.iter().map(TemplateArtifact::name).collect();
                    break 'applied self.fail(
                        out,
                        Some(name),
                        format!(
                            "Missing artifact namer for the artifacts ‘{}’ (service slot \
                             ‘{NAMER_SLOT}’)",
                            names.join("’, ‘")
                        ),
                    );
                };
                for artifact in &artifacts {
                    let id = artifact_id(artifact);
                    let named = match artifact {
                        TemplateArtifact::File { media_type, extension, .. } => ArtifactRef {
                            id: &id,
                            entry: false,
                            media_type,
                            extension: Some(extension),
                            output: None,
                            folder: false,
                        },
                        TemplateArtifact::Folder { .. } => {
                            ArtifactRef { id: &id, entry: false, media_type: "", extension: None, output: None, folder: true }
                        }
                    };
                    paths.push((artifact.name().to_string(), namer.url_of(&named, &shipper.scope).as_str().to_string()));
                }
            }
            context.artifacts = paths;
            let mut shipped = Vec::new();
            for artifact in &artifacts {
                let (artifact_name, extension, media_type, apply, bytes, place) = match artifact {
                    TemplateArtifact::File { name, extension, media_type, apply, bytes, source } => {
                        (name, extension, media_type, *apply, bytes, source.as_deref())
                    }
                    TemplateArtifact::Folder { files, .. } => {
                        let files = files.iter().map(|(path, bytes)| (RelPath::new(path.as_str()), bytes.clone())).collect();
                        shipped.push(Artifact::folder(artifact_id(artifact), files));
                        continue;
                    }
                };
                let bytes = if apply {
                    let Ok(text) = std::str::from_utf8(bytes) else {
                        let detail = format!(
                            "Invalid artifact ‘{artifact_name}’: a file applied as a template must be text encoded as UTF-8"
                        );
                        break 'applied self.fail(out, Some(name), detail);
                    };
                    let mut applied = context.clone();
                    applied.html = media_type == "text/html";
                    match engine.render_text(template, text, place, &applied, &handle) {
                        Ok(text) => text.into_bytes(),
                        Err(detail) => {
                            break 'applied self.fail(out, Some(name), format!("{detail} (in the artifact ‘{artifact_name}’)"));
                        }
                    }
                } else {
                    bytes.clone()
                };
                shipped.push(Artifact::bytes(artifact_id(artifact), media_type.clone(), bytes).with_extension(extension.clone()));
            }
            let text = match engine.render(template, &context, &handle) {
                Ok(text) => text,
                Err(detail) => break 'applied self.fail(out, Some(name), detail),
            };
            let composed = if is_html(&self.output) {
                let empty = context_with_regions_left_out(regions, &context);
                match engine.render(template, &empty, &handle) {
                    Ok(skeleton) => Some(composed_regions(regions, skeleton)),
                    Err(detail) => break 'applied self.fail(out, Some(name), detail),
                }
            } else {
                None
            };
            shipped.extend(shipper.take());
            let mut entry =
                Artifact::bytes(regions.entry.clone(), regions.media_type.clone(), text.into_bytes())
                    .as_entry();
            entry.refs.extend(regions.refs.iter().cloned());
            entry.refs.extend(shipped.iter().map(|artifact| artifact.id.clone()));
            let set = match out.table(&self.document_table()) {
                Ok(set) => set,
                Err(error) => break 'applied self.fail(out, Some(name), error),
            };
            let reports = match set.insert_entry_with(entry, &beside) {
                Ok(reports) => reports,
                Err(violation) => break 'applied self.fail(out, Some(name), violation),
            };
            let refused: Vec<_> = shipped.into_iter().filter_map(|artifact| set.insert(artifact).err()).collect();
            reports.into_iter().for_each(|report| out.diags.push(report));
            for violation in refused {
                self.fail(out, Some(name), violation);
            }
            if let Some(composed) = composed {
                match out.table(HTML_REGIONS) {
                    Ok(table) => *table = composed,
                    Err(error) => self.fail(out, Some(name), error),
                }
            }
        }
        for detail in shipper.take_warnings() {
            out.diags.push(Diagnostic::warning(
                TemplateWarning { template: name.to_string(), output: self.output.output.to_string(), detail },
                nowhere(&stage_name(self.output.output.as_str())),
            ));
        }
    }
}

/// `Shipper` is the composer's implementation of [`TemplateShipper`]. The composer creates
/// one `Shipper` for each application of a compose template.
///
/// A `Shipper` obtains the path of each shipped file from the artifact namer, and stores
/// the file until the composer adds it to the output's artifact set. It also stores the
/// warnings of the template engine until the composer reports them.
struct Shipper {
    /// The artifact namer contributed to [`NAMER_SLOT`], or `None` if none is contributed.
    namer: Option<Arc<dyn ArtifactNamer>>,
    /// The naming scope of the run, which the artifact namer receives with each file.
    scope: NamingScope,
    /// The shipped files, each with its path, in the order in which they were first
    /// shipped. A file shipped again with the same stem, content and media type is stored
    /// once.
    shipped: Mutex<Vec<(Artifact, String)>>,
    /// The distinct warnings of the template engine, in the order in which they were first
    /// given.
    warnings: Mutex<Vec<String>>,
}

impl Shipper {
    /// Removes the shipped files from the `Shipper` and returns them, in the order in which
    /// they were first shipped.
    fn take(&self) -> Vec<Artifact> {
        let mut shipped = self.shipped.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *shipped).into_iter().map(|(artifact, _)| artifact).collect()
    }

    /// Removes the warnings from the `Shipper` and returns them, in the order in which they
    /// were first given.
    fn take_warnings(&self) -> Vec<String> {
        std::mem::take(&mut *self.warnings.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl TemplateShipper for Shipper {
    fn warn(&self, detail: String) {
        let mut warnings = self.warnings.lock().unwrap_or_else(PoisonError::into_inner);
        if !warnings.contains(&detail) {
            warnings.push(detail);
        }
    }

    fn ship(&self, file: ShippedFile) -> Result<String, String> {
        let ShippedFile { stem, extension, media_type, bytes } = file;
        let Some(namer) = &self.namer else {
            return Err(format!("Missing artifact namer for the shipped file ‘{stem}.{extension}’ (service slot ‘{NAMER_SLOT}’)"));
        };
        let mut digest = Fnv1a64::new();
        digest.write_bytes(&bytes);
        digest.write_str(&media_type);
        let id = ArtifactId::new(FEATURE, digest_name(&name_safe(&stem), &digest));
        let mut shipped = self.shipped.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, path)) = shipped.iter().find(|(artifact, _)| artifact.id == id) {
            return Ok(path.clone());
        }
        let named =
            ArtifactRef { id: &id, entry: false, media_type: &media_type, extension: Some(&extension), output: None, folder: false };
        let path = namer.url_of(&named, &self.scope).as_str().to_string();
        let artifact = Artifact::bytes(id, media_type, bytes).with_extension(extension);
        shipped.push((artifact, path.clone()));
        Ok(path)
    }
}

/// Returns the text of the output region `region` as the composer passes it to the
/// template engine. On HTML, the text of the content and of each piece is wrapped in the
/// `<div>` element of the region ([`region_element`]).
fn placed(output: &RegionsOutput, region: &Region) -> String {
    let name = region.name.as_str();
    let text = region.text();
    if is_html(output) && composed_kind(region) == Some(ComposedKind::Html) {
        region_element(name, &text)
    } else {
        text
    }
}

/// Returns the identity in the output's artifact set of the file or folder `artifact` that
/// a compose template ships: `compose:<name>`, where `<name>` is the name of the artifact.
fn artifact_id(artifact: &TemplateArtifact) -> ArtifactId {
    ArtifactId::new(FEATURE, artifact.name())
}

/// Returns the tables of `registry` that the compose template `template` lists
/// ([`Template::reads`]), in the order of its list. A name that is not the name of a table
/// of `registry` is left out.
fn tables_read<'r>(registry: &'r FlmRegistry, template: &'r Template) -> impl Iterator<Item = &'r TableEntry> + 'r {
    template.reads.iter().filter_map(|name| registry.table_named(name.as_str()))
}

/// Returns the data form of each table that the compose template `template` reads, under
/// the name of the table ([`TemplateContext::tables`]). `composer` is the composer that
/// applies `template`, and `cx` is its context. The returned map contains every table that
/// [`tables_read`] returns, except an external table for which the caller of the run
/// installed no value.
///
/// # Errors
///
/// Returns an error message in the following cases:
///
/// - `template` lists a table that `composer` itself writes.
/// - The data form of a table cannot be written as JSON, because it contains a map key that
///   begins with `$`.
/// - The composer did not declare the read of a table, or a table that is not external is
///   not present. Neither occurs in a run of a plan: [`ComposeStage::needs`] declares a read
///   of every listed table that the composer does not write, and this read is required if
///   the table is not external.
fn table_values(
    composer: &ComposeStage,
    cx: &StageCx<'_>,
    template: &Template,
) -> Result<Map<String, Value>, String> {
    let projection = StageProjection::new(cx);
    let mut tables = Map::new();
    for entry in tables_read(cx.registry(), template) {
        let name = entry.def.name.as_str();
        if composer.writes(entry) {
            return Err(format!(
                "Invalid table ‘{name}’ in ‘reads’: a compose template may not read a table made from its own result"
            ));
        }
        let table = match cx.view().get_erased(name).map_err(|error| error.to_string())? {
            Some(table) => table,
            None if entry.external => continue,
            None => return Err(format!("Missing table ‘{name}’")),
        };
        let value = serde_json::to_value(entry.def.ty.project(&**table, &projection))
            .map_err(|error| format!("Failed to convert the table ‘{name}’ to JSON: {error}"))?;
        tables.insert(String::from(name), value);
    }
    Ok(tables)
}

/// Returns the values that the composer passes to the template engine ([`TemplateContext`])
/// for the output `output`: the output regions `regions`, the tables `tables` that the
/// compose template reads, the metadata `metadata`, the settings `config` of the compose
/// template, and the paths `artifacts` of the files that the compose template ships.
fn context(
    output: &RegionsOutput,
    regions: &Regions,
    tables: Map<String, Value>,
    metadata: Value,
    config: Map<String, Value>,
    artifacts: Vec<(String, String)>,
) -> TemplateContext {
    let mut values = Vec::new();
    let mut pieces = Vec::new();
    for region in &regions.regions {
        let text = placed(output, region);
        if let Some(place) = region.piece {
            pieces.push(PieceValue {
                name: region.name.to_string(),
                place: String::from(place.as_str()),
                text: text.clone(),
                words: region.words.clone().unwrap_or_default(),
            });
        }
        values.push((region.name.to_string(), text));
    }
    TemplateContext { html: is_html(output), regions: values, pieces, tables, metadata, config, artifacts }
}

/// Returns the kind of the entry of the output region `region` in the table
/// [`HTML_REGIONS`], or `None` if the region has no entry in this table. The content and
/// each piece have entries of the kind [`ComposedKind::Html`], and the page's title has an
/// entry of the kind [`ComposedKind::Words`]. Every other region, such as the stylesheets,
/// is part of the skeleton.
///
/// Both [`composed_regions`] and [`context_with_regions_left_out`] call this function, so
/// that the regions that have an entry in the table are exactly the regions that are left
/// out of the skeleton.
fn composed_kind(region: &Region) -> Option<ComposedKind> {
    if region.piece.is_some() || region.name.as_str() == region::CONTENT {
        Some(ComposedKind::Html)
    } else if region.name.as_str() == region::TITLE {
        Some(ComposedKind::Words)
    } else {
        None
    }
}

/// Returns a copy of `context` in which the regions that have an entry in the table
/// [`HTML_REGIONS`] are empty ([`composed_kind`]). In the copy, the `<div>` elements of the
/// content and of each piece are empty, and the page's title is empty. The other regions
/// and the words of each piece are unchanged. Applying the compose template to the copy
/// gives the skeleton of the page ([`ComposedRegions::skeleton`]).
fn context_with_regions_left_out(regions: &Regions, context: &TemplateContext) -> TemplateContext {
    let mut empty = context.clone();
    for (name, text) in &mut empty.regions {
        let Some(region) = regions.get(name) else { continue };
        match composed_kind(region) {
            Some(ComposedKind::Html) => *text = region_element(name, ""),
            Some(ComposedKind::Words) => text.clear(),
            None => {}
        }
    }
    for piece in &mut empty.pieces {
        piece.text = region_element(&piece.name, "");
    }
    empty
}

/// Returns the value of the table [`HTML_REGIONS`] for the output regions `regions` and the
/// skeleton `skeleton` of the page. The table has an entry for each region to which
/// [`composed_kind`] gives a kind, in the order of the output regions.
fn composed_regions(regions: &Regions, skeleton: String) -> ComposedRegions {
    let mut composed = Vec::new();
    for region in &regions.regions {
        let Some(kind) = composed_kind(region) else { continue };
        let text = match kind {
            ComposedKind::Html => region.text(),
            ComposedKind::Words => region.words.clone().unwrap_or_default(),
        };
        let name = region.name.as_str();
        composed.push(ComposedRegion { id: region_id(name), name: String::from(name), kind, text });
    }
    ComposedRegions { skeleton, regions: composed }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::hash_map::DefaultHasher;

    fn hash_of(options: &ComposeOptions) -> u64 {
        let mut hasher = DefaultHasher::new();
        options.hash(&mut hasher);
        hasher.finish()
    }

    #[test]
    fn two_equal_options_hash_equal_whatever_the_order_of_their_entries() {
        let with = |entries: &[(&str, Value)]| {
            let mut config = Map::new();
            for (key, value) in entries {
                config.insert(String::from(*key), value.clone());
            }
            let mut options = ComposeOptions::default();
            options.template_config.entry(String::from("html")).or_default().insert(String::from("simple"), config);
            options
        };
        let inner = |a: i64, b: i64| {
            let mut map = Map::new();
            map.insert(String::from("a"), Value::from(a));
            map.insert(String::from("b"), Value::from(b));
            map
        };
        let mut reversed = Map::new();
        reversed.insert(String::from("b"), Value::from(2));
        reversed.insert(String::from("a"), Value::from(1));
        let first = with(&[("x", Value::from("one")), ("y", Value::Object(inner(1, 2)))]);
        let second = with(&[("y", Value::Object(reversed)), ("x", Value::from("one"))]);
        assert_eq!(first, second);
        assert_eq!(hash_of(&first), hash_of(&second));
        let other = with(&[("x", Value::from("one")), ("y", Value::Object(inner(1, 3)))]);
        assert_ne!(hash_of(&first), hash_of(&other));
    }

    #[test]
    fn a_repeated_warning_is_kept_once_in_the_order_first_given() {
        let shipper = Shipper { namer: None, scope: NamingScope::default(), shipped: Mutex::new(Vec::new()), warnings: Mutex::new(Vec::new()) };
        shipper.warn(String::from("first"));
        shipper.warn(String::from("second"));
        shipper.warn(String::from("first"));
        assert_eq!(shipper.take_warnings(), vec![String::from("first"), String::from("second")]);
    }
}
