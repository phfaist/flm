# AI guide

This page is the entry point of the AI guides: pages written for an AI agent that is
about to write FLM documents, embed the FLM library in a program, or extend it. It
states what FLM is, defines the vocabulary every AI guide uses, gives an author's
reference of the language and of the `flm` program, maps the library and its standard
package, and points at the page to load next. Each statement links the API item or the
guide section that documents it in full.

How to use the AI guides: load this page first; it is enough on its own for writing documents
and for the everyday embedding flow. For deeper work, load at most one more page from
[Where to look next](#where-to-look-next) beside it.

## What FLM is

- **FLM** ("flexible latexlike markup") is a markup language for documents. Its syntax is
  borrowed from LaTeX: `\emph{…}`, `\begin{env}…\end{env}`, blank lines between
  paragraphs. Each construct says what a part of the document *means*; a backend decides
  what it becomes in one output format (plain text, HTML, rendered LaTeX, recomposed LaTeX). FLM takes
  LaTeX's syntax but not its processing model: parsing never expands a macro, an author
  never steps a counter, and there is no page model.
- **`flm-core`** ([`crate`]) is the Rust library that implements FLM: it parses source,
  processes the parsed document through a pipeline it derives from what the caller asks
  for, and renders it. It is built on [techy](crate::techy), a parser toolkit for
  LaTeX-like languages, and on [untechxt](crate::untechxt), a Unicode-to-LaTeX table and
  encoder; it re-exports both, and a dependent writes `flm_core::techy` and
  `flm_core::untechxt` rather than depending on those crates itself.
- **`flm-host`** is the host library: it finds and reads a document's files, reads the
  front matter and the extensions it uses, combines settings, prepares the registry and
  the plan, runs the library and writes the outputs. Its default cargo feature `fs` reads
  files and writes outputs on disk; without it the crate performs no input or output and
  compiles for WebAssembly. Its default features `parallel` and `docs` turn on those of
  `flm-core` (the thread pool, the documentation texts), so a program on `flm-host`
  chooses both through it; a program with one thread, such as a WebAssembly module,
  builds it without default features, with `session`, and marks its thread as a worker thread. Under further cargo features it reads image files
  (`graphics`), fetches and formats citation entries (`citations`) and serves the live
  preview (`watch`).
- **`flm`** is the `flm` program over the host library: `flm render`, `flm check`,
  `flm watch` (the live preview; `--no-server`, `-o OUTPUT` to write each build,
  `--final`), `flm app` (opens documents in the desktop application; `FLM_APP` gives its
  program), `flm lsp` (a language server; cargo feature `lsp`, on by default), `flm
  schema`, `flm info`, `flm dump` and `flm cache` (`list`; `clean NAME…`
  or `clean --all`; each takes `--cache-dir DIR`). The short form `flm INPUT [-p] [-O]
  [-o]` renders with `-o`, else opens the app or `flm watch` per the key `open_in`
  (`"app"`, `"watch"`) of `~/.flm/settings.json`, whose key `citations_github_token` (a
  token, or `null` for none) serves the citation keys `github:OWNER/REPO`. `flm render`,
  `flm check`, `flm watch` and `flm lsp` keep the results of costly work in the program's
  cache, a folder shared by all documents, and take the options `--cache-dir DIR`,
  `--no-cache` and `--cache-max-size SIZE` ([the
  cache](crate::guide::command_line#the-cache)). See [The flm command-line
  tool](crate::guide::command_line).
- **`flm-info`** describes an *environment* (a registry, a plan, the package factories):
  the query API `Environment` and its typed views (features, commands with their
  arguments and roles, settings, workflows and plans, namespaces), the description as
  JSON with its JSON Schema, a tree of documentation pages written as FLM source, and the
  engine of `flm dump`. Its core needs `flm-core` alone and builds for WebAssembly; its
  cargo feature `flm-host` describes a document prepared by the host library. `flm info`
  is built on it ([Describing an environment](crate::guide::embedding#describing-an-environment-the-crate-flm-info)).
- **`flm-ext`** is the extension layer: it finds and loads *extensions*, sets of files
  found by name that provide packages, written as data (the engine `data`), in
  JavaScript (the engine `js`, run by QuickJS under the cargo feature `quickjs`) or
  compiled to a WebAssembly module (the engine `wasm`, run by wasmi under the cargo
  feature `wasm`; a Rust extension is written against the guest client `flm_ext::guest`,
  the cargo feature `guest`) or, from the same Rust source, compiled into the program
  (the engine `native`, under the cargo feature `native`), and
  lets their features reach `flm-core` through an interface that mirrors `flm-core`'s
  own items. See [Extensions](crate::guide::extending#extensions).
- **`flmdoc`** is a Rust extension compiled into the program (engine `native`): the markup
  of documentation pages, a Markdown-style code span between backticks, the constructs
  `docitem`, `\docsignature`, `\docsummary`, `docdetails`, `docparams`/`\docparam`,
  `docentries`/`\docentry`, `docinlinelist`/`\item`, `\docjsontype`, `\docfield`, the facts
  as key–values of `docitem`, `\docparam`, `\docentry` and `\item` (`declared-by=…`,
  `modes=…`, `repeatable`, …; `flmdoc` writes their labels and words), and the reference
  to a page `\docref{path}{text}` with the render setting `flmdoc.link_style` (`none`, the
  default: the text and the path in brackets; `path`: a link to `PATH.html`).
  `flm info` writes its pages in it; a document uses it with `use: [flmdoc]`
  ([the extension flmdoc](crate::guide::extending#writing-documentation-pages-the-extension-flmdoc)).
- **`phfpack`** is a Rust extension compiled into the program (engine `native`), written
  against the guest client `flm_ext::guest` alone: notation and quantity macros for
  quantum information in formulas (bras and kets, norms, operators, gates, groups,
  entropies), with delimiters drawn at the size a use asks for, the backtick form, and
  macros a front matter declares under `flm.features.phfqit.macro_definitions`. A document uses it
  with `use: [phfpack]` ([A Rust extension, end to
  end](crate::guide::extending#a-rust-extension-end-to-end)).
- **The other shipped extensions** come with the `flm` program, compiled in under its cargo
  feature `bundled-extensions` (on by default), as `flmdoc` and `phfpack` do:
  `profile-pdf-latex` (the profile `pdf-latex`), `profile-tty` (the profile `tty`: the text
  output with terminal escape sequences, painted from its style marks),
  `syntax-highlight` (the highlighting of code listings) and `math-techxt` (the math
  processor `techxt`: formulas rendered as Unicode text on the text and HTML outputs,
  written as LaTeX on the LaTeX outputs), written in Rust; `math-mathjax`
  (JavaScript: the default math processor); `jsuserdefs` (JavaScript: placeholder functions,
  macros, environments and special character sequences computed by JavaScript snippets that
  the settings `jsuserdefs.placeholder_functions`, `.macros`, `.environments` and `.specials`
  hold; [functions written in the
  settings](crate::guide::command_line#functions-written-in-the-settings)); `letter`
  (JavaScript: a compose template for letters in HTML and in rendered LaTeX);
  `lecturenotes` (data: a compose template for HTML) ([Where extensions are looked
  for](crate::guide::command_line#where-extensions-are-looked-for)).

Two facts constrain everything a caller does:

- **`flm-core` performs no input or output**: no file, no network, no process. A caller hands in text and takes out values
  ([`Artifact`](crate::core::artifact::Artifact)s); when a document includes other
  files, the caller supplies an [`InputResolver`](crate::lang::InputResolver) that finds
  and reads them. The only file access in `flm-core` is the test tool
  [`dump::golden`](crate::dump::golden).
- **No document content can make the library panic**: every problem a document can
  cause is a diagnostic or a typed error. [`crate::guide::panics`] lists every public item
  that can panic, each under a condition a document cannot bring about.

## Vocabulary

The AI guides use these terms with exactly these meanings. Each definition is the
canonical one; the link leads to where the term is documented in full.

### The document

| term | definition | canonical location |
|---|---|---|
| element | the value that says what a node means: a declaration with a stable dotted type name, identified by the element value itself (its allocation) and not by its name | [`ElementSpec`](crate::model::element::ElementSpec) |
| element value | one allocation of an element; a family of related commands is one element type with one element value per command (`\section` and `\subsection` are two values of `flm.heading`) | [elements and aspects](crate::guide::concepts_overview#elements-and-aspects) |
| aspect | a piece of behavior attached to an element when the feature registers it and read back through a trait object; it is evaluated per occurrence of the element and reads no options | [elements and aspects](crate::guide::concepts_overview#elements-and-aspects) |
| fragment, tree, document | a fragment is one piece of source as the parser delivered it (its tree, its source, its parse diagnostics); a tree is one placement of a fragment's node tree in a document, numbered by the document's arena; a document is its content (the tree arena, the traversal list and the resolution map) and the option values bound on it, and nothing else | [`Fragment`](crate::model::doc::Fragment), [`TreeId`](crate::model::addr::TreeId), [`Doc`](crate::model::doc::Doc) |
| raw tree, structured tree | a raw tree is a tree the block-structure rewrite has not laid out: it stays as parsed, without paragraphs and with its text unresolved (the capability `flm.blocks.raw`); a structured tree is a tree that rewrite has laid out in paragraphs and blocks, with its text resolved (`flm.blocks.structured`) | [`RAW`](crate::stdlib::features::blocks::RAW), [`STRUCTURED`](crate::stdlib::features::blocks::STRUCTURED) |
| frozen tree | a document tree after the rewrite stages have run: it is never changed again, and everything a later stage computes about it is stored in tables beside it, keyed by node address | [frozen trees and computed data](crate::guide::concepts_overview#frozen-trees-and-computed-data) |
| structural elements | the elements of the node shapes no feature declares: text, comments, containers, groups of each class, paragraph breaks, template placeholders, fields (`flm.field`), the values of the keys of a key-value argument (`flm.key-vals.value`), and the macros and environments a parse could not attribute to any feature (`flm.unknown.macro`, `flm.unknown.environment`) | [`StructuralElements`](crate::lang::structural::StructuralElements) |
| content region | a run of sibling nodes laid out together: a fragment's top level, a body, an argument, a group's children; the block-structure pass lays each out as blocks, inline, or opaque (its region layout) | [`crate::lang::rewrites::blocks`] |
| block, paragraph, block role, displayed item | a block is content laid out vertically among other blocks (a paragraph, a list, a heading, a float); a paragraph is the block that holds running text, and it holds no block; an element's block role ([`BlockRole`](crate::model::aspects::BlockRole): `Block`, `Inline`, `Displayed`, `BlockDecorator`) says whether a node is a block, inline content, a displayed item or a decorator attached to its block; a displayed item stands inside its paragraph, set on lines of its own, with the whitespace on both sides removed (`\[…\]`, `$$…$$`, the six display-math environments); text after a block is a new paragraph, text after a displayed item with no blank line continues its paragraph | [paragraphs, blocks and displayed items](crate::guide::concepts_overview#paragraphs-blocks-and-displayed-items) |
| opaque region, verbatim region, opaque wrapper | an opaque region is a part of a tree that the rewrite passes carry over untouched (mathematics and verbatim content, the content of an opaque wrapper, the entries of a key-value or comma-separated argument except for the content of each value); the lowering copies mathematics and verbatim content unchanged and writes an opaque wrapper through its children; a verbatim region is a run of raw text in which no markup character means anything, always inside a group of the verbatim class; an opaque wrapper is a group with no delimiters (`flm.opaque-wrapper`) that the parser places around the content of an argument or a body declared `with_opaque_wrapper()`, of every characters-only group, of every comma-separated argument of plain characters, and of a proof title that begins with a star, so that the element reads the text as typed (`\cite`'s keys, `\label`, `\ref`, `\hyperref`'s target, a proof's back-reference) | [opaque regions](crate::guide::concepts_overview#opaque-regions) |
| field, tack-on argument | a field is a macro that a construct absorbs as data rather than as content (`\label` after a heading; `\\`, `\label`, `\tag` and `\nonumber` in a display-math body); a tack-on argument is the argument through which a construct absorbs the field macros written at its position in a call, after the arguments declared before it | [fields](crate::guide::concepts_overview#fields-data-a-construct-reads) |
| scoped package | a set of element declarations that can be written only where the package is on the scope stack: inside the environment bodies and arguments whose declarations refer to the package by name, for instance `\item` inside a list's body or `\caption` inside a float's body, or in a parsing state that a program builds with `BuiltLang::scoped_package` | [`ScopedPackageDef`](crate::lang::mint::ScopedPackageDef) |
| parsing state, scope stack | a parsing state is what the parser knows at one point of a source: the tokenizer rules, the parsing mode, the scope stack and FLM's data; the scope stack is the ordered list of packages in which a command name is looked up, innermost first; every parse starts from the language's initial state, whose stack (the standard stack) holds every feature's package, unless the program passes a state of its own (through `flm-host`, the request's `root_state`: a Rust function from the built language to a state, called at each build; no key of the front matter and no option of the `flm` program sets it) | [parsing from a state of your own](crate::guide::embedding#parsing-from-a-state-of-your-own) |
| state event, standard state | a state event is a request carried by a change of parsing state that the parse driver resolves during the parse; an argument or a body declares it (`ArgDef::event`, `BodyDef::event`; the method `event` in an extension; as data, the key `events`, a list of the names `standard-state`, `standard-scope`, `exit-math-context`); `StandardScope` and `StandardState` restore the scope stack or the whole of the standard state of the parse, which is the language's initial state unless `ParseOptions::standard_state` sets another | [`FlmEvent`](crate::lang::FlmEvent) |
| synthesized value | a small tree that a stage builds while a run is under way, held outside the document's trees and numbered per stage invocation; a consumer brings it up to date through value catch-up before reading it as document content | [synthesized values](crate::guide::concepts_overview#synthesized-values) |
| movable content, tied to its place | movable content is content shown only away from where it is written, possibly several times, through a copy shown again (the `alt` value of a heading or of a `\caption`); a node is tied to its place when a copy shown again replaces it (`InCopy`: a footnote; a display-math environment, copied without the `\label` fields of its lines, is not replaced), when one of its reference points is numbered (an `equation`), or when one has a label (a line with `\tag` and `\label`); content is movable when no node in it, at any depth, is tied to its place; `tied_nodes` returns those nodes with their reason; the block-structure pass reports each as the Error `flm.movable.tied-to-place` for an argument or a key's value declared `ArgDef::movable()` (`movable: true`), and an element for the value of a key it shows only elsewhere; no stage skips movable content | [`crate::lang::movable`], [movable content](crate::guide::concepts_overview#movable-content) |
| diagnostic, condition | a diagnostic reports a problem with a document: a severity (Error, Warning or Note), a position, and a typed condition with its data; its message is written for a person and is not a stable interface. A condition is the typed body of a diagnostic, identified as `flm.<feature>.<condition>` | [diagnostics](crate::guide::concepts_overview#diagnostics) |

### The registry and the pipeline

| term | definition | canonical location |
|---|---|---|
| registry | the frozen record of everything the language and the pipeline consult for a set of features: the elements, stages, tables, capabilities, lowering rules, backends, outputs, workflows, option types and services the features declared, built once and shared by every document, plan and run | [`crate::core::registry`] |
| feature | a Rust value that contributes a related bundle of things to a registry (elements, stages, tables, lowering rules, backends, services, settings) through the feature builder | [`FlmFeature`](crate::core::registry::FlmFeature) |
| package | a named bundle of features together with the packages it builds on | [`PackageEntry`](crate::core::registry::PackageEntry) |
| stage | one unit of work of the pipeline: it declares the capabilities it provides and requires, the tables it reads and writes, its effect (compute, check, or input/output) and its scope (once per tree, or once per document), and the plan decides whether and when it runs | [`Stage`](crate::core::stage::Stage) |
| rewrite stage | a stage that runs before the document's trees are frozen, turns one tree into another, reads no computed data, and publishes the trees it produced in a table named after the capability it provides | [`RewriteStage`](crate::core::stage::RewriteStage) |
| assembly stage, placing command, site | an assembly stage is a stage of a feature that adds trees to a document when the document is made, before any run, before the author's trees, after them, or at a site; a placing command is a command whose node places a tree of the document; a site is one use of a placing command in an author's tree | [`AssemblyStage`](crate::core::assembly::AssemblyStage), [`crate::lang::placing`], [`Site`](crate::core::assembly::Site) |
| capability | a registered dotted name for a state of processing that a stage brings about, such as `flm.blocks.structured` | [`CapabilityDef`](crate::core::registry::CapabilityDef) |
| demand, workflow | to demand a capability is to ask the plan for a stage that provides it; a workflow is a named set of demands together with the choices that go with them | [`PlanRequest`](crate::core::plan::PlanRequest), [`WorkflowDef`](crate::core::registry::WorkflowDef) |
| plan | the list of stages that satisfies a plan request, in dependency order and grouped in batches; a pure value of the registry and the request, with nothing of any document in it | [`Plan`](crate::core::plan::Plan) |
| run | one execution of one plan over one document; it owns the frozen trees, the store and the diagnostics | [`Run`](crate::core::run::Run) |
| table | typed data that one stage writes beside the frozen trees and other stages read; its identity is its registered dotted name, never its Rust type, and that name is also a capability | [`Table`](crate::core::data::table::Table) |
| store | the run's collection of computed tables: one writer per table, a declared write always installs a value, and every read and write is checked against the stage's declarations at the access site | [`Computed`](crate::core::data::store::Computed) |
| external table | a table that no stage of the run writes: the caller installs its value when the run is constructed | [`Externals`](crate::core::run::Externals) |
| value catch-up | the work done on demand when something comes to render a synthesized value: the plan's rewrites and the per-tree stages the consumer depends on run over that one tree, and what they compute goes into a catch-up store that a view reads on top of the run's store | [value catch-up](crate::guide::concepts_overview#value-catch-up) |
| service, service slot | a service is a value that can be shared across threads which one feature supplies for another feature, or for the embedding program, to use; a service slot is the declaration, by the feature that owns an interaction, of a dotted name, the type of the values the slot takes and its arity | [`crate::core::services`] |
| peer declaration | a feature's forward declaration of an element, element type, table, service slot, scoped package or backend that another feature owns; the registry build resolves it after every feature has registered | [`PeerName`](crate::core::registry::PeerName) |
| set aside (a rule) | a lowering rule is set aside when a peer declaration it depends on resolves to nothing: it is excluded from rule selection and from the completeness check, and the registry build records one Note and succeeds | [`PeerName`](crate::core::registry::PeerName) |
| configuration, option type, settings | a feature's configuration is the plain Rust value the feature is constructed from, fixed when the registry is built; an option type is a plain Rust struct a feature declares, whose values are set on a document or on a render request (its binding says which); settings are configuration and option values written as data, one map per feature | [settings, options and configuration](crate::guide::concepts_overview#settings-options-and-configuration), [`crate::model::options`], [`crate::core::settings`] |
| collection, refinement | a collection is a name for a set of capabilities that any feature may add to: demanding it demands every member, and it can be demanded but never provided; a refinement is a capability that refines a parent capability: providing it satisfies a demand for the parent, and at most one refinement is the parent's default | [`CollectionDef`](crate::core::registry::CollectionDef), [refinement](crate::guide::pipeline#refinement) |
| output | a name a caller asks for to have something produced (`text`, `html`, `latex-rendered`, `latex-recomposed`), which ties together the capability the plan must reach, the table that holds the resulting artifact set, and the entry artifact's media type and file extension | [`OutputDef`](crate::core::registry::OutputDef) |

### Rendering

| term | definition | canonical location |
|---|---|---|
| backend | the registration bundle for one output format: the elements its emitter writes natively, a lowering stage, an emit stage and a final stage | [`BackendDef`](crate::core::registry::BackendDef) |
| lowering | rewrites each frozen tree into a presentation tree for one backend, by applying the lowering rule selected for each element, in rounds, until only elements the backend writes natively remain; the result is computed data in the table `flm.lowered.<backend>` | [backends, lowering, and outputs](crate::guide::concepts_overview#backends-lowering-and-outputs) |
| lowering rule | a named registry entity written for one element: it declares what it requires, reads and produces, and implements `Lower`, which stages the element's presentation for one backend | [`LoweringRule`](crate::core::lowering::LoweringRule) |
| to stage a node | to build it into the tree that a lowering rule or a rewrite hook is producing, through the context the rule or hook is handed; the staged nodes exist in that tree only | [`Lowerer`](crate::core::lowering::Lowerer) |
| emitter | a backend's emit stage: it walks the lowered trees and writes the output's bytes into a table, from which the backend's final stage makes the artifact set | [backends, lowering, and outputs](crate::guide::concepts_overview#backends-lowering-and-outputs) |
| artifact, artifact set, entry artifact | an artifact is one file's worth of output held as a value (a folder artifact holds the files of a folder), identified by its producer and a name and never by a path; an artifact set is the artifacts of one output, at most one of which is the entry artifact, the one that represents the output as a whole | [`Artifact`](crate::core::artifact::Artifact), [`ArtifactSet`](crate::core::artifact::ArtifactSet) |
| output region, final stage | an output region is one named part of an output's entry artifact (the content, each piece placed beside it, and on HTML the stylesheets, the scripts, the title and the language); a backend's final stage assembles the entry artifact from the regions in a layout of its own, and a host may assemble the same regions through a template of its own instead | [`Regions`](crate::core::region::Regions), [output regions and the final stage](crate::guide::concepts_overview#output-regions-and-the-final-stage) |
| presentation element, presentation tree | a presentation element is an element that never occurs in a source document: lowering rules stage nodes of presentation elements and a backend's emitter writes them; a presentation tree is a lowered tree, built from presentation elements | [`FeatureBuilder::presentation_element`](crate::core::registry::FeatureBuilder::presentation_element), [`crate::stdlib::backends::pres`] |
| piece, own tree, content | a piece is a part of the output that a backend places before or after the document's content (the title, the table of contents, the list of footnotes, the bibliography), unless the author places it with a command; it has one of two forms. A *value*: a synthesized value that the piece's builder stage builds once into a table named for the piece (the title, the authors, the date, the abstract). A *tree of the document*: a node of the piece's element that the `pieces` feature adds to every document, in a tree of its own, the piece's *own tree*, or in the tree placed at the author's command (the table of contents and the lists of notes and of cited works: the node is a marker, which holds nothing, or the list's heading when that heading is a heading of the document, and whose rule writes a block of that heading and of the list that a builder stage wrote into a table). The *content* of a document is its trees without the own trees of the pieces | [`PieceForm`](crate::core::piece::PieceForm), [`Piece`](crate::core::piece::Piece), [`trees`](crate::stdlib::backends::pieces::trees) |
| accepted unrenderable element | an element the plan request lists, per backend, as one the backend need not render: the plan builds anyway, and each occurrence lowers to a childless `flm.pres.unsupported` node with one Error diagnostic | [`PlanRequest::unsupported`](crate::core::plan::PlanRequest::unsupported) |
| style and script definition | a stylesheet or a script that a feature's output depends on, recorded in the registry under an identifier; a lowering rule or an emitter requires it by identifier, and the backend decides its delivery | [`StyleDef`](crate::core::registry::StyleDef) |
| recomposed LaTeX, style file | the recomposed LaTeX is the output of the `latex-recomposed` backend: the document written back as LaTeX source that stays as close as possible to what the author wrote; a style file is the `.sty` file written beside the recomposed LaTeX document, holding exactly the definitions that document needs | [`latex_recomposed`](crate::stdlib::backends::latex_recomposed), [`style`](crate::stdlib::backends::latex::style) |
| rendered LaTeX, contract | the rendered LaTeX is the output of the `latex-rendered` backend: resolved content (numbers, references, table of contents, notes computed by FLM) for LuaLaTeX alone, one `\flmx…` command or environment per presentation element, every payload field a key of its key-value argument; the contract is that set of commands, keys, roles and kind tokens, stated as data, which a LaTeX template redefines by registering code under a role or kind (`\flmxDefineBlock{<role>}{…}{…}`); a style file `<stem>.<hash>.sty` (stem `flmx`) is always written. A product independent of the recomposed LaTeX | [`latex_rendered`](crate::stdlib::backends::latex_rendered), [`contract`](crate::stdlib::backends::latex_rendered::contract) |
| package request, definition piece, LaTeX hook | on the LaTeX outputs, a lowering rule requires LaTeX packages (`flm.latex.pkg.<name>`) and units of LaTeX definitions (`flm.latex.def.<name>`) by identifier; the style file holds what the document required; a LaTeX hook is a macro or environment the recomposed LaTeX writes and the style file defines with a plain default, which a user redefines in the preamble; most constructs' hooks have a switch, a render option that writes the construct in ordinary LaTeX instead | [`packages`](crate::stdlib::backends::latex::packages), [`LatexPreambleDef`](crate::stdlib::backends::latex::LatexPreambleDef), [`preamble`](crate::stdlib::backends::latex::preamble), [LaTeX package requests, definition pieces and hooks](crate::guide::concepts_overview#latex-package-requests-definition-pieces-and-hooks) |

### References and numbering

| term | definition | canonical location |
|---|---|---|
| reference point | one place in a document that can be referred to, numbered, or given an anchor (a heading, an equation line, a theorem, a footnote) | [`RefPoint`](crate::model::aspects::RefPoint) |
| label | the text an author writes as `\label{type:label}` after a construct, which the construct reads as a field and attaches to its reference point; the label type (the part before the colon) must be one the point accepts, and a label may be written only once in a document | [reference points, labels and anchors](crate::guide::concepts_overview#reference-points-labels-and-anchors) |
| anchor | the identifier a link points at for a reference point, computed once by the refs feature and written by the backends as the link target | [`ANCHORS`](crate::stdlib::features::refs::ANCHORS) |
| reference site | one place that points at a reference point (a `\ref`, a `\hyperref`, a proof's back-reference, a term link) | [`RefSite`](crate::model::aspects::RefSite) |
| counter, counter style | a counter is a dotted name under which things are counted in document order; a counter style says how a counter value is shown (the number template, the prefix words, the delimiters, the join texts) | [`CounterDecl`](crate::stdlib::features::numbering::CounterDecl), [`CounterStyleDecl`](crate::stdlib::features::numbering::CounterStyleDecl), [counters and counter styles](crate::guide::concepts_overview#counters-and-counter-styles) |
| xnote, xnote kind | an xnote is a piece of text set apart from the running text, marked where it belongs and shown elsewhere or in place (a footnote, an endnote, a side note); an xnote kind is one way of being an xnote, declared by the feature's configuration | [`xnotes`](crate::stdlib::features::xnotes) |
| user definition | a macro, environment or special character sequence that a document's author or the host defines by substitution (a name, an argument syntax, a template and the parsing modes it is defined for) | [`Definition`](crate::lang::rewrites::userdefs::Definition) |
| template language | FLM text with placeholders (`#1`, `#{name}`, `#{body}`, paths `#{author.0.name}`, functions `#[f]{a, b}`), conditionals and the loop `\Foreach`, compiled once when the registry is built; user definitions, metadata pieces, number templates, within templates, list label templates, heading title templates, theorem heading templates and the defterm lead-in are written in it | [the template language shared by features](crate::guide::concepts_overview#the-template-language-shared-by-features) |

### The host and the `flm` program

| term | definition | canonical location |
|---|---|---|
| host | any program that embeds the library; the host library `flm-host` is the one shipped with the project | the crate root of `flm-host` |
| front matter | the block of YAML between a first line `---` and the next `---` line of a file: its root keys are the author's metadata (title, authors, date, abstract, and any other key; a key declared as a field is checked against its JSON Schema), and the reserved key `flm` holds the document's settings | [the front matter](crate::guide::command_line#the-front-matter) |
| extension | a set of files found by name on the host's search path (`NAME.yaml`, or a folder `NAME/` holding `flmextension.yaml`) that provides one or more packages; its manifest's engine reads it: `data` (settings, workflows, compose templates) or `js` (features written in JavaScript) | [extensions](crate::guide::command_line#extensions), [writing one](crate::guide::extending#extensions) |
| `use` entry | `LOCATOR` or `LOCATOR#PACKAGE`: the locator names a compiled package or an extension (never a path; `@` allowed at its start, `:` reserved), `#PACKAGE` one of the extension's packages, `_` when absent | [extensions](crate::guide::command_line#extensions) |
| compose template | the host's text with named places for the parts of an output's entry artifact (its output regions), with settings it declares (a JSON Schema with marks, written under `compose.template_config.OUTPUT.NAME`) | [compose templates](crate::guide::command_line#compose-templates) |
| path with a root, root, bare path, place | the one syntax of a path that a compose template, an extension's code and a setting marked `path` give: `ROOT:PATH` with the roots `self`, `ext+NAME` (an extension the document uses, by its `use` name), `std`, `doc`, `cwd` and `https`; an absolute path is `doc:` and itself; a bare path (no `:`) is relative to the folder of its *place*, the file it is written in; a text with no place (one given to `eval`) refuses a bare path and `self:` | [paths with a root](crate::guide::command_line#paths-with-a-root), `flm_ext::paths` |
| mark | a name attached to a node of a settings schema under `x-flm-marks`: `merge-object-key-values` (combined key by key: a collection of named entries entry by entry, an entry of a collection of records field by field, and `compose.template` output by output; where the schema admits another form beside the map, as the one name of `compose.template`, that form replaces the lower sources whole, and a map over it starts from no entry), `remove-key-when-value-is-false`, `set-to-default-with-null` (decide how sources combine), `sort-object-keys` (each source's keys in the order of their names), `path` (each text a path, given the root of its origin), `markup` (each text FLM markup; the node's keyword `x-flm-markup: {layout: inline\|blocks}` says how it is read). `path` and `markup` apply by the type of their node (only to values of the types its `type` lists, which tells apart `anyOf`/`oneOf`/`allOf` alternatives at one path); the four others apply by path, whatever the type | [`Mark`](crate::core::settings::Mark), [the marks of a setting](crate::guide::command_line#the-marks-of-a-setting) |
| progress sheet, row, scope | a build's record of what it does: a tree of rows (one per piece of work a person may wait for: a stage, a conversion, a fetch, a program run), each with a kind (dotted name), optional title and label, a state, an optional count; the work writes it through a `Scope` and never reads it but for the cancellation; the host reads snapshots and may cancel | [`crate::progress`], [following a build](crate::guide::embedding#following-a-build) |
| log line, log sink | text for a person about what a build does (level `Error`, `Warn`, `Info`; a source), received by the host's `LogSink`; never a problem of the document, which is a diagnostic | [`LogSink`](crate::progress::LogSink) |

The host's terms are canonical in the `flm_host` modules `seed`, `extensions` and
`packages`, and in the crate `flm_ext`, which this crate's documentation cannot link
(the compose template is [`Template`](crate::stdlib::features::compose::Template)); the links of this table
lead to the command-line guide.

**Words the AI guides do not use**, with what replaces them (an agent reading older
text or code comments meets them): *accepted hole* → accepted unrenderable element;
*fixed skeleton*, *skeleton* → the backend's final stage (for a composed page: the rest
of the page, outside its regions); *façade* → the [`Lowerer`](crate::core::lowering::Lowerer)
(or the [`BlockCutter`](crate::lang::rewrites::blocks::BlockCutter), the
[`BlockStructurer`](crate::lang::rewrites::blocks::BlockStructurer), the
[`Expander`](crate::lang::rewrites::userdefs::Expander)); *forced deduction* → provider
selection; *the ladder* → the rule selection order; *scratch store* → catch-up store;
*mode twins* → per-mode definitions; *data package*, *package written as data* → extension (of the engine `data`); *seed* →
front matter; *a fact of the machine* → a value that depends on the machine the program
runs on; *citation style* for the citations feature's `style` → citation counter style
(*citation style* is the host's CSL file only); *safe key* → safe label; *minted*,
*mint* (outside the `mint` module) → assigned, created or derived; *stamped point* → a
[`LatexPoint`](crate::stdlib::backends::latex::LatexPoint) node; *roster* → the
collected declarations, the registered names; *fallback gate* → fallback provider;
*worker-thread contract* → worker-thread requirement; *raw piece* → raw node
(`flm.pres.latex.raw`).

## Writing FLM documents

This section is the author's reference in short; [FLM language
syntax](crate::guide::language_syntax) is the full one, and [The flm command-line
tool](crate::guide::command_line) describes the program. Everything below describes the
standard features as the `flm` program configures them, which is the library's default
configuration except for the few values listed under [the program's
defaults](crate::guide::command_line#the-programs-defaults).

### A document file

An FLM document is a UTF-8 text file, by convention named `*.flm`. It may begin with a
front matter; the rest is the content:

```text
---
title: A short paper
author: [A. Author, B. Author]
date: 2026
flm:
  parsing: {dollar_math: false}
  features:
    headings: {numbering: all-numbered}
---
\section{Introduction}\label{sec:intro}

FLM marks \emph{what} each part is. See \ref{sec:results}.\footnote{A note.}

\section{Results}\label{sec:results}

\begin{equation}
  E = mc^2 \label{eq:energy}
\end{equation}
By \eqref{eq:energy}, \(E\) grows with \(m\).
```

- The title, the authors, the date and the abstract (`title`, `author`, `date`, `abstract`,
  the last read as blocks) are FLM text (`title: The \emph{Art} of \(x^2\)`),
  shown before the content. In a YAML text quoted with `"`, a backslash is doubled.
- Under `flm`: `use` (packages, compiled or of extensions, by name), `features` (each feature's settings, with
  `enabled: false` to switch it off and keep them; `false` is its shorthand), `parsing` (`comments`, `comment_prefix`, `dollar_math`),
  `feature_order` (one chain `NAME < NAME < … < NAME` of features' names, or a list of
  chains), `layout` (`blocks`, `inline` or `auto`), `default_profile` (the profile when `-p` gives none). In the primary file, any
  other key under `flm` stops the program with status 2 ([the front
  matter](crate::guide::command_line#the-front-matter)). `flm schema` prints the JSON
  Schema of every settings key, as one file writes it: where the sources are combined key
  by key (a collection, an entry of a collection of records, `compose.template`,
  `compose.template_config`) it
  requires no key, and the program reports a new entry that lacks a required field when it
  reads the settings ([printing the
  schema](crate::guide::command_line#printing-the-schema-of-the-settings)); it suggests, without restricting, the compiled packages
  and the extensions installed on the search path for `use` and `initial_use`, and the
  processors among them for `math`.
- An included file (`\input`) may have a front matter too: its metadata and, under `flm`,
  only `parsing` (how its own content is read) and `input_as` (the file opens with a
  heading; see the row *included files* below). Any other key under `flm` in an included
  file is reported, and the file's content is still included.
- Headings are **not numbered** unless the settings say so: the key
  `headings.numbering`, a [`HeadingNumbering`](crate::stdlib::features::headings::HeadingNumbering)
  written `nothing-numbered` (the default), `all-numbered` or `{up-to-depth: 2}`.
  Equations are numbered by default.

### Characters read specially

| written | meaning |
|---|---|
| `\name` (ASCII letters), `\c` (one non-letter) | a command; whitespace after a letter name is part of the command (`\emph x` takes `x` as its argument; `\nope and` prints `\nopeand`) |
| `{…}` | a group (inline content) or a mandatory argument |
| `%%` to the end of the line | a comment; the line break belongs to it, so `word%% c` joins the line to the next |
| a lone `%` | **refused** (`flm.lang.percent-forbidden`), kept as a character; write `\%` for a percent sign |
| `$` | **refused** (`flm.lang.dollar-math-disabled`) unless the front matter sets `flm.parsing.dollar_math: true`; write `\(…\)`, `\[…\]`, or `\$` for a dollar sign |
| a blank line | a paragraph break |
| `\(…\)`, `\[…\]` | inline and display mathematics |
| `~` | a non-breaking space; whitespace to the paragraph layout (below) |
| `\%` `\#` `\&` `\$` `\{` `\}` `\textbackslash` `\ ` | the character itself (`\ ` is a space never merged with the spaces around it; whitespace to the paragraph layout, as `~` is) |
| `\@` | nothing: a hint that a period ends an abbreviation (`cf.\@ the`) or a sentence (`NASA\@.`) |
| `---`, `--`, `...`, two backticks and `''`, `"`, `'` | em dash, en dash, ellipsis, curly quotes (typographic substitutions; not inside mathematics, verbatim content or text kept as typed: `\cite` keys, labels) |

A run of spaces and line breaks inside a paragraph is one space. `~` and `\ ` are
whitespace to the paragraph layout: removed at the edges of a paragraph and of a quotation's
line, between blocks and before `\cite` or `\footnote` (`word~\cite{a}` is `word\cite{a}`);
ignored where a command ignores whitespace (`\footnote{~}` is empty, `\item[~]` is
`\item[]`), except in text a command reads as typed or with its markup (a `\cite` key, a
label, a proof's back-reference, a term), where they are part of the text (`\cite{~a}`
cites `~a`, `[~*lem:a]` is a malformed back-reference); kept everywhere else, each a space
of its own, never merged with the spaces around it (`a~~b` keeps both). A command written in
text that no feature declares is an Error
([`UnresolvableCommand`](crate::techy::core::constructs::UnresolvableCommand), matched by
its `IDENTIFIER`) and is kept as written; an unknown environment is an Error and its body is still read. Inside
mathematics, under the math processor `math-passthrough`, an unknown command is accepted without a report; a
command of another feature (`\href`, `\section`) is declared for text only, so inside a formula it is
such an unknown command. Under the `math-mathjax` extension, a command that MathJax's packages do not
define is an Error inside a formula too.

**Lists between commas** (key-value arguments such as `\section[…]`, `\ref[…]`,
`\includegraphics[…]`, and the comma-separated keys of `\cite` and targets of `\ref`):
whitespace and comments around a key, `=`, a value or an item are ignored; empty entries
are ignored (`\ref{eq:a,,eq:b}`: two targets); a comma or `=` inside braces, a command's
argument or a formula is content; in a comma-separated argument, `=` is always an ordinary
character (`\ref{eq:a=b}`: the label `eq:a=b`); a value with a comma or `]` goes in braces
(`alt={A plot, zoomed}`), and after the closing brace only whitespace and comments may
precede the next comma (else the Error `core.arguments.unexpected-content-after-value`);
braces around several entries make them one; `\cite` and `\ref` always take braces, never
a single token ([the
rules](crate::guide::language_syntax#key-value-arguments-and-comma-separated-arguments)).

### The commands of the standard features

| construct | written | notes |
|---|---|---|
| inline styles | `\emph{…}` `\textbf{…}` `\textit{…}` `\texttt{…}` | [`textstyles`](crate::stdlib::features::textstyles) |
| headings | `\section` `\subsection` `\subsubsection` `\paragraph` `\subparagraph`, each `\cmd*[numbered=…, toc=…, alt={…}]{Title}\label{sec:x}` | levels 1 to 5; the star is `numbered=false` and nothing else; the bracket holds key-values, not a short title (`\section[Short]{…}` is the Error `flm.key-vals.unknown-key`); `alt={Short}` is the alternative title the table of contents shows (a reference still shows the full title; `alt` without a value is the Error `flm.heading.missing-value`); the value of `alt` must be movable content: no footnote, no numbered or labeled construct (each one the Error `flm.movable.tied-to-place`, left as written); `pdfbookmark` is reserved (Warning); label types `sec`, `topic`; the default configuration also has the heading kind `backmatter` (level 1, no counter, no command), the default heading kind of the headings of the lists of notes, of the list of cited works and of the table of contents ([`headings`](crate::stdlib::features::headings), [`BACKMATTER`](crate::stdlib::features::headings::BACKMATTER)) |
| labels | `\label{type:label}` after a construct that declares it | a field, not a command: after `\emph{x}` it is an unknown macro ([labels](crate::guide::language_syntax#writing-a-label)) |
| references | `\ref[options]{type:label}`, `\ref{eq:a,eq:b}`, `\hyperref[type:label]{text}` | shows the target's number, else its content, else the label; options `noprefix`, `S` (capitalized word), or a variant name (`lowercase`, `abbreviated`, `capital`) ([`refs`](crate::stdlib::features::refs)) |
| mathematics | `\(…\)`, `\[…\]`, environments `equation` `align` `gather` and their starred forms | inside the six environments only: `\\[spacing]`, `\label{eq:x}`, `\tag{A}`/`\tag*{A}`, `\nonumber` (`\notag` is not one of them); `\eqref{eq:x}` shows `(3)`; text in a formula: `\text{…}` and `\textnormal` `\textup` `\textrm` `\textmd` `\textbf` `\textit` `\textsl` `\textsc` `\textsf` `\texttt` `\mbox`, whose argument is ordinary FLM content ([`math`](crate::stdlib::features::math)) |
| verbatim content | `\verbtext+…+`, `\verbcode[lang]+…+`, `\verba[lang]+…+` (any delimiter; `{…}` `[…]` `<…>` `(…)` nest), `\begin{verbatimtext}…\end{verbatimtext}`, `\begin{verbatimcode}[lang]…\end{verbatimcode}` (a block) | no character is special inside ([`verbatim`](crate::stdlib::features::verbatim)) |
| lists | `itemize`, `enumerate`, `description`; `\item[tag]\label{item:x}` | optional `[label=(#{alph}), ref=#{alph}]` or a short form `[(i)]`, `[1.]`, `[-]`; a tag with a comma or `=` goes in braces: `\item[{a, b}]`, `\item[tag={x=1}]` (`\item[a, b]` is two keys, each the Error `flm.key-vals.unknown-key`); a `description` item needs a tag; nothing but whitespace and comments before the first `\item` ([`lists`](crate::stdlib::features::lists)) |
| footnotes | `\footnote[\label{fn:x}]{content}` | the label goes **inside the optional argument**, never after the footnote; the space before `\footnote` is removed, `~` included ([`xnotes`](crate::stdlib::features::xnotes)) |
| hyperlinks | `\href{address}{text}`, `\url{address}`, `\email{address}` | the address is raw text up to the balancing `}` (`%` and `#` are characters there) ([`href`](crate::stdlib::features::href)) |
| citations | `\cite[note]{key1,key2}`, `\R[S]\cite{key}`, `\R[I]\cite{key}` | adjacent `\cite` calls are one mark; `\cite` removes the space before it (`~` included) and writes its own; `\R` writes "ref."/"refs." before the mark (`S`: capitalized, `I`: no word) ([`citations`](crate::stdlib::features::citations)). The `flm` program finds entries by key prefix: `arxiv:`, `doi:`, `manual:{…}`, `bib:` ([citations](crate::guide::command_line#citations)) |
| lists of notes and of cited works | `\printxnotes`, `\printxnotes[footnote,endnote]`, `\printbibliography` | exist only where the setting `print_command` of `xnotes` or `citations` is on (off by default: an unknown command); the list is placed at the command as content, and a template does not place it; a command in an xnote of a listed kind writes the list in that xnote's entry, inside the list of the xnote's kind, and nowhere where that list is not written; it holds every xnote of its kind (every cited work), also those after the command; a list placed twice is the Error `flm.pieces.shown-twice`; a name that is no xnote kind `flm.xnotes.unknown-kind`; `\printxnotes` placing a list inside content that the list holds (an xnote of the list's kind, or an xnote of another kind whose list the list holds, through any number of lists: a footnote placing the endnotes and an endnote placing the footnotes are two Errors; the content of an xnote of a listed kind written inside another xnote is held by the list of its own kind alone) `flm.xnotes.list-inside-note`, with data `kind`, `note_kind` and `between`, reported by a render only (not under `check`, not on the recomposed LaTeX, which writes no list), the list written nowhere, and a heading of the document above it still standing (numbered, listed) at the command; the heading of each list has four settings, in each xnote kind and in `citations`: `heading_title` (`Footnotes`, `References`; `null` for none), `heading_kind` (`backmatter`), `heading_labels` (none), `document_heading` (`false`: the title of the list, written only above entries, no number, anchor, label or line in the table of contents; `true`: a heading of the document of that kind at the list's place, numbered, labeled and listed as its kind says, also above an empty list); the table of contents has the same four settings in `toc` (`heading_title`: `Contents`), its place is before the content ([`headings::list`](crate::stdlib::features::headings::list)) |
| defined terms | `\begin{defterm}{term}\label{topic:x}\aliasterm{terms} body \end{defterm}`, `\term[ref]{shown}` | a term link matches the term exactly (case and markup count) ([`defterm`](crate::stdlib::features::defterm)) |
| theorems | `theorem` `proposition` `lemma` `corollary` `conjecture` `definition` `remark` (one shared count), `proof`; `\begin{lemma}[Title]\label{lem:x}\noproofref …` | label types `thm` `prop` `cor` `lem` `rem` `def` `dfn` `x` `topic`; a proof's back-reference `\begin{proof}[*lem:x]` (shown) or `[**lem:x]` (recorded only); a `theorem`/`proposition`/`lemma`/`corollary` that no proof refers back to and that has no `\noproofref` is the Warning `flm.theorems.missing-proof` ([`theorems`](crate::stdlib::features::theorems)) |
| quotations | `quote` (with `\text{…}`, `\lines{…}`, `\attributed{…}`, `\block{…}` sections), `blockquote`, `address` | text written directly in `quote` outside a section is an Error; in `\lines` and `address`, `\\` ends a line and `\indent` at a line's start indents it (`~` does not: it is removed there) ([`quote`](crate::stdlib::features::quote)) |
| floats | `figure`, `table` with `\caption[alt=…]{…}`, `\label{figure:x}`, `\nonumber` in the body | `figure` holds exactly one `\includegraphics`; `table` one `cells` environment or one image; the caption's `alt` is what a reference to an unnumbered float shows, and must be movable content, as a heading's `alt`; the label type is the float type's name ([`floats`](crate::stdlib::features::floats)) |
| images | `\includegraphics[alt=…, width=5cm, height=…]{path}` | by default only inside a float's body; lengths in `pt`, `mm`, `cm`, `in` ([`graphics`](crate::stdlib::features::graphics)) |
| tables of cells | `\begin{cells} \celldata<H>{A & B} \celldata{1 & 2 \\ 3 & 4} \end{cells}`, `\cell<styles>[row;col]{…}` | by default only inside a `table` float ([`cells`](crate::stdlib::features::cells)) |
| annotations | `\phf{passage}`, `\phf[remark]`, `\phf … \endphf` | exist only for an annotator the settings configure (`annotations.annotators`); none by default ([`annotations`](crate::stdlib::features::annotations)) |
| included files | `\input{file.flm}` | read relative to the including file's folder; a file whose front matter says `flm: {input_as: {heading: section, label: 'sec:x'}}` becomes a heading of its own ([`input`](crate::stdlib::features::input)); such a file included in an xnote of a listed kind is written in the xnote's entry, nowhere where that list is not written |
| user definitions | `\name…` as the settings define it | a document cannot define a command: no `\newcommand`; definitions are settings of the `userdefs` feature (below) ([`userdefs`](crate::stdlib::features::userdefs)) |

**Label types by construct**: heading `sec`, `topic`; equation line `eq` (only a line
that can be numbered); list item `item`; footnote `fn`; theorem `thm`, `prop`, `cor`,
`lem`, `rem`, `def`, `dfn`, `x`, `topic` (not on `proof`); term definition `term`,
`topic`; float the float type's name (`figure`, `table`). A label of a type the
construct does not accept is the Error `flm.refs.label-type-not-accepted` and labels
nothing.

**User definitions in the front matter** (the settings of the `userdefs` feature, read as
[`UserdefsData`](crate::stdlib::features::userdefs::UserdefsData); each entry a
[`DefinitionData`](crate::stdlib::features::userdefs::DefinitionData)):

```yaml
flm:
  features:
    userdefs:
      macros:
        hi: {content: "Hello, #1!", args: "{"}
        vec: {content: {text: "arrow", math: "\\vec{#1}"}, args: "{"}
        unit: {content: "#{n} #{u}", args: [{syntax: optional, name: u}, {code: "{", name: n}], defaults: {u: m}}
        pair: {content: "(#1, #2)", args: [{syntax: delimited-group, delimiters: ["<", ">"]}, "{"]}
      environments:
        note: {content: "[Note: #{body}]"}
```

`args` gives each argument's syntax as a structured syntax or as an argument code. The
structured syntax is a map whose key `syntax` names a standard kind (`mandatory`,
`optional`, `star`, `marker`, `delimited-group`, `optional-delimited-group`,
`any-delimited-group`, `optional-any-delimited-group`, `braced-only`, `embellishments`,
`key-vals`, `key-value`, `comma-list`, `chars-group`, `verbatim`, `tack-on`, `terminated`)
with the kind's parameters beside it (`delimiters: ["<", ">"]`, `markers`, `marker`,
`terminator`, `fields`, …: [the kind as
data](crate::lang::mint::ArgStdKind#the-kind-as-data)). An argument code is its shorthand
(`{` or `m` mandatory, `[` or `o` optional, `*` or `s` star, `v` verbatim, `r<c1><c2>` a
`delimited-group`, and others: [the table of argument
codes](crate::lang::mint::codes#the-codes)), written alone or under the key `code` of a
map; `chars-group`, `key-vals`, `key-value`, `comma-list`, `tack-on` and a `terminated`
argument with an `opener` or a `head` have no code. A `tack-on` argument absorbs the
fields written at its position in a call, as `\section{…}` absorbs `\label{…}`:
`{syntax: tack-on, fields: [{name: label, args: [{syntax: chars-group}], repeatable: true}]}`;
a template cannot refer to it. A map holds exactly one of `syntax` and `code`, beside the
argument's `name`, `layout`, `opaque_wrapper`, `movable`, `docs`, `mode`, `scoped`,
`events` (state events by name: `standard-state`, `standard-scope`, `exit-math-context`)
and `role`. A placeholder is replaced by the argument's content nodes and nothing else,
whatever its `opaque_wrapper`. Two kinds are not content ([rules and an
example](crate::guide::language_syntax#arguments-that-are-lists-or-maps)): a `comma-list`
argument `keys` is a list of content (`\Foreach{k}{#{keys}}[join={, }]{#{k}}`, `#{keys.0}`),
and a `key-vals` argument `o` a map (`#{o.alt}`, content, or a list or a map for a key whose
declared `value` has the syntax `comma-list` or `key-vals`, as in
`keys: [{name: styles, value: {syntax: comma-list}}]`; `true` for a key without `=`, as in
`\IfBooleanT{#{o.draft}}{…}`, which also reads `draft=true` and `draft=false`; absent for a
key not written; the last entry of a key counts; the plain form is content). A `key-vals`
argument accepts the keys that `keys` lists, and any other key only with `additional_keys:
true` (`false` by default; no `keys` and no `additional_keys`: no key accepted); a template
that reads a key which the argument does not accept is refused when the registry is built
(`flm.userdefs.bad-placeholder`), and `#{o}` whole, passed to a command or to a function, is
always readable. Declare `additional_keys: true` where the template passes `#{o}` on to a
command, and beside it, in `keys`, each key whose value that command reads as a `comma-list` or
`key-vals`, with the same `value` (`keys: [{name: styles, value: {syntax: comma-list}}]`): the
value of an additional key is content, so the command would receive it as one item. The
default value of both kinds is the text between the delimiters (`defaults: {o:
'numbered=false'}`); a definition that reads or passes on their entries is expanded
in the recomposed LaTeX. The text is kept as typed only where the template places the
placeholder in an argument that its command reads as typed (`\cite{#1}`, `\ref{#1}`). An
argument that is content, placed as an item of a list, is one item, commas
included: with the content `\cite{#1}`, `\mycite{a,b}` cites the one key `a,b`. A list or a map
(of an argument, the metadata or a function) that is the only content of an entry gives its
entries, and an absent or blank value gives none: with a `comma-list` argument `keys`,
`\cite{#{keys}}` cites each key, and `\section[numbered=false, #{o}]{…}` passes on the options
of a `key-vals` argument `o`, which override the default before them ([the
rule](crate::guide::language_syntax#lists-given-to-a-command)). In every key-value argument,
the last entry of a repeated key counts, and an entry with a key that the argument does not
accept (an empty key and a key with a command included) is the Error
`flm.key-vals.unknown-key`, reported for the command that receives the entry, and the entry is
not read (it is not in the map `#{o}`): for a key passed on with `#{o}`, the command of the
template, at the use site. The error is repeated for each copy of the content, such as a title
in a table of contents, or an argument of a use that the recomposed LaTeX writes expanded. An
item of a `comma-list` is no key, so
`{=b}` is one item. `movable: true` is read on the use sites a plan keeps (the
recomposed LaTeX keeps those of the `per-plan` definitions); a use site a plan expands is
checked through its expansion. Other keys: `defaults`, `argument_number_offset`,
`block_role` (`block`, `displayed`, `{inline: {absorb_before: …, absorb_after: …}}` or
`{block-decorator: leads|trails|free}`; inline content by default), `expand`
(`per-plan`, the default, or `always`), `overrides`, `docs`. In a template,
`#{author.0.name}` is a value below a name's value (values are content, texts, numbers,
truth values, lists, maps or absent; a missing step is absent, and a list or map written
anywhere but in an entry of a list argument is the Error `flm.userdefs.unwritable-value`).
A placeholder that is the argument of a command stands in braces (`\textbf{#1}`; `\textbf#1`
is refused, `flm.userdefs.bad-placeholder`; formula commands such as `\frac#1#2` are not
concerned), and no placeholder provides a star or an embellishment: pass a key on
(`\section[#{o}]{#{title}}`; [the
rule](crate::guide::language_syntax#what-a-template-passes-on)).
Four tests: `\IfProvidedTF` (the use wrote the argument; arguments and `#{body}` only),
`\IfValueTF` (a value exists, a default included), `\IfBooleanTF` (a written marker,
`true`, a nonzero number, a non-empty list or map, or content or a text that is the word
`true`; blank content, an empty text and the word `false` do not hold, and any other content
or text is the Error `flm.userdefs.bad-truth-value`), `\ifblank`/`\notblank` (nothing
there; `false` and `0` are not blank). The loop is
`\Foreach{variable}{list}[join={, }, join_last={ and }, join_pair={ and }, skip_blank]{body}`;
a placeholder function is `#[f]{a, b}`, registered by a feature or written in the
settings of `jsuserdefs`. The rules are under [the template
language](crate::guide::language_syntax#the-template-language).

### Checking and rendering with the `flm` program

```text
$ flm check paper.flm                         # every check, no output; problems on stderr
$ flm check -p html paper.flm                 # also the problems found while making the HTML
$ flm render paper.flm > paper.html           # the default profile `html`: a complete HTML page
$ flm render -p text paper.flm                # plain text
$ flm render -p latex-recomposed -o out/paper.tex paper.flm   # paper.tex, paper-flmrecomposed.HASH.sty
$ flm render -p latex-rendered -o out/paper.tex paper.flm     # paper.tex, paper-flmx.HASH.sty; lualatex twice
$ flm render -p pdf-latex -o out/paper.pdf paper.flm          # extension profile-pdf-latex; latexmk -lualatex in a temp folder; paper.pdf alone
$ flm render -p tty paper.flm | less -R       # extension profile-tty: the text with escape sequences (bold, italic, underline, colors, OSC 8 links; tables framed; block images drawn with half-block characters, svg via resvg in the program, pdf via ImageMagick; -O tty.colors=none|standard|rich; -O tty.graphics_cell_width_pt=6 -O tty.graphics_cell_height_pt=12); -o out/ writes index.ansi
$ flm render -c 'Some \emph{text}.' -p text   # a document given on the command line
$ flm render -O text.width=60 -p text paper.flm               # one setting, YAML one-line form
$ flm render --use syntax-highlight paper.flm                 # one package more, after the front matter's `use`
$ flm info                                    # the environment at a glance: packages, features, workflows
$ flm info '\section'                         # a command's page, looked up by name
$ flm info -d paper.flm settings/text         # the settings in effect for paper.flm, with where each was written
$ flm info --json -r features/refs            # a feature and every page below it, as JSON
$ flm check --json-messages paper.flm         # messages as JSON records on stderr, one per line
$ flm dump --help                             # inspect trees, tables and outputs as JSON
```

- Each problem is printed as `error:` (or `warning:`, `note:`), the message, an `at
  FILE:LINE:COL` line and `inside …` traceback lines; a last line counts errors and
  warnings ([problems reported by render and
  check](crate::guide::command_line#problems-reported-by-render-and-check)).
- Exit status of `flm render` and `flm check`: 0 done (warnings allowed); 1 the document has errors or an output could
  not be written; 2 the command could not start (arguments, front matter, settings,
  package, profile, workflow); 3 a failure of the program itself. `flm dump` has statuses of its
  own ([exit status of flm dump](crate::guide::command_line#exit-status-of-flm-dump)).
- `flm info [PATH…]` describes the environment (never the content): pages with paths
  `packages/NAME`, `features/NAME`, `features/NAME/macros/MACRO` (also `environments/`,
  `specials/`, `scopedpackages/PKG/…`), `settings/FEATURE`, `settings/parsing`,
  `settings/front-matter`, `workflows/NAME`, `namespaces/NS/NAME`, `program/`,
  `program/paths`, `program/extensions`. A name that is no path is looked up (`section`,
  `text.width`, `flm.refs.resolve`). `-d DOC` describes that document's environment; the
  build options (`-p`, `--use`, `--initial-use`, `--math`, `--extensions-dir`, `-O`) shape
  the environment described, never how the pages print. Text output at the terminal's
  width (`COLUMNS`), else 80 columns; on a terminal painted with the profile `tty`, without
  colors when `NO_COLOR` is set and not empty; `--json` prints `{meta, pages: […]}` (`meta`:
  `kind: info`, `flm` version, `format: 1`), each page `{path, kind, title, summary, body,
  children}`; `-r` writes children as full pages. Status 0 shown (warnings allowed), 2
  arguments, document, environment, or a path and name with no page, 3 a failure of the
  program ([flm info](crate::guide::command_line#describing-the-environment-flm-info)).
- `flm lsp [--network on-save|always|never] [--extensions-dir DIR]… [--cache-dir DIR |
  --no-cache] [--cache-max-size SIZE] [-v]` is a language server on standard input and
  output (never `--stdio`), language identifier `flm`: the problems of `flm check` after
  each change, hover, definition, references, document symbols, completion (names, keys,
  and values by the [role](crate::guide::extending#what-an-argument-holds-its-role) of the
  argument). An open file that an open primary file includes is processed as part of it:
  open the primary file too, else its labels are undefined. `on-save` (default) sends no
  request while an open file of the document has unsaved changes. Status 0 after
  `shutdown` and `exit`, 1 for another end. Claude Code starts it from a plugin's
  `.lsp.json`: `{"flm": {"command": "flm", "args": ["lsp"], "extensionToLanguage":
  {".flm": "flm"}}}` ([the language
  server](crate::guide::command_line#working-in-an-editor-with-the-language-server-flm-lsp)).
- `--json-messages` (any command but `flm dump`, before or after its name): standard
  error carries one JSON object per line, a header `{"kind":"messages","flm":…,"format":1}`
  then records `diagnostic` (`severity`, `id`, `data`, `message`, `place`, `frames`,
  `made_from`), `problem` (`severity` `error` or `warning`, `message`, `place`: a problem
  that stopped the command, or the program's own error or warning, such as `flm info`'s
  warning about a documentation text shown as plain text), `summary` (`errors`,
  `warnings`), `build` (the preview; a `build` with no `log` `build N done` before the
  next `build` was cancelled), `written` (`flm watch -o`: `number`, `folder`, `files`
  relative to `folder`, once a build's files are written), `log` (`level`, `source`,
  `text`), `progress`
  (`fraction`, `text`, `row`; every 500 ms while a build runs, when it changed; also
  for `flm watch`).
- `render` and `check` draw a progress line on standard error when it is a terminal and
  no `--json-messages` is given
  (`[########------------] 42% Converting graphics figure-3.pdf`, at most 80 columns,
  from 500 ms into a build). Log lines at `error` and `warn` always
  print (`SOURCE: warning: TEXT`); `info` lines (extensions' `console.log`, citation
  requests and waits) under `-v` only
  ([progress of a build](crate::guide::command_line#progress-of-a-build)).
  A place: `file`, `line` from 1, `column` from 1 in bytes, and in a file's parsed content
  `offset` (bytes from the top of the file) and `end`; none in a front matter or manifest
  ([records](crate::guide::command_line#messages-as-json-records---json-messages)).
- A document with errors writes no output unless `--continue-with-errors` is given.
  `flm watch` continues through errors by default (`--no-continue-with-errors`, or
  `--final`, stops each build at them); its pages carry source spans by default
  (`--no-source-spans`; `flm render --source-spans` writes them too).
- A plain `flm check` does not report what is found only while an output is made: a
  missing image file, a failed conversion, a list's or a float's or a table of cells'
  mistakes (reported at lowering). Use `flm check -p html` to see them.
- `-p NAME` gives the profile: it uses the extension `profile-NAME` when one exists (on
  the search path or compiled in), after the document's packages, and runs the workflow
  `NAME`; without `-p`, the front matter's `default_profile`, else `html` (`check` for
  `flm check`). No workflow `NAME` is status 2 ([profiles and
  workflows](crate::guide::command_line#profiles-and-workflows)).
- A command produces every output of its workflow, or the one `-f` names. Standard output
  receives one file in total: more (the recomposed LaTeX with its style file; the
  rendered LaTeX, always with its style file; a workflow of two outputs) is status 1; give `-o FILE` or `-o FOLDER/`. `-o NAME` gives every file
  one stem: `NAME` less the extension of any output the command produces (`paper.html`,
  `paper.txt`, `paper` all give `paper`), `index` in a folder; entry `STEM.EXT`, other
  files `STEM-NAME.EXT`. A workflow listing `latex-recomposed` with `html`, `text` or
  `latex-rendered` cannot be planned (status 2); `latex-rendered` with `html` or `text`
  can. `flm render --help` lists the program's compose templates for each output (`-t`);
  the program's default is `simple` for each, the library's `none`. `compose.template` is one
  name for every output or a map by output: maps of several sources are combined output by
  output (`template: {html: article}` keeps `simple` for the others), one name replaces the
  lower sources, and a map over one name starts from no entry (an output it lacks uses `none`).
  A compose template's settings are given under the output's name, then the template's
  name: `-O 'compose.template_config={latex-rendered: {article: {documentclass: report}}}'`.
  The `latex-rendered` templates are written with the delimiters `<<* *>>`, `<<< >>>`,
  `<<!-- -->>`.

### Mistakes an author makes most often

1. A `%` comment or a `$` formula written as in LaTeX: use `%%` and `\(…\)`.
2. `\label` written after `\footnote{…}`, or inside a float's body nested in a group:
   the footnote's label goes in its optional argument; a float's fields must be written
   directly in its body.
3. A label type the construct does not accept (`\section{…}\label{eq:x}`).
4. `\section[Short title]{…}`: the bracket holds key-values only.
5. `\includegraphics` outside a float, `\begin{cells}` outside a `table` float, unless
   the settings make them global (`graphics.global`, `cells.global`).
6. A command defined in the document's body (`\newcommand`): define it in the front
   matter under `flm.features.userdefs`.
7. `\notag` in a display-math body: write `\nonumber`.
8. Expecting a misspelled command inside a formula (`\(\alpah\)`) to be reported: inside
   mathematics an unknown command is kept without a report under `math-passthrough` (the
   `math-mathjax` extension reports it); outside mathematics an unknown command
   (`\alpha` in running text) is an Error.

## The modules of flm-core and their layering

`flm-core`'s modules:

| module | what it holds |
|---|---|
| [`crate::model`] | the document model: [names](crate::model::names), [addresses](crate::model::addr), [elements](crate::model::element) and [aspects](crate::model::aspects), [fragments and documents](crate::model::doc), [assembly of a document from its files](crate::model::assemble), [option types](crate::model::options), the [digest](crate::model::digest) |
| [`crate::lang`] | FLM's language over techy: [building the language](crate::lang::build), [parsing](crate::lang::parse), [building techy packages from element declarations](crate::lang::mint) (minting), the [recursion guard](crate::lang::guard), the [three rewrite passes](crate::lang::rewrites) (included files spliced, user definitions expanded, block structure), [copies into synthesized values](crate::lang::copy), the [check of movable content](crate::lang::movable) |
| [`crate::core`] | the processing framework: [computed data](crate::core::data) ([tables](crate::core::data::table), [the store](crate::core::data::store)), the [registry](crate::core::registry), [plan construction](crate::core::plan), the [runner](crate::core::run), [stages](crate::core::stage), [services](crate::core::services), [lowering rules](crate::core::lowering), [artifacts](crate::core::artifact), [output regions](crate::core::region), [pieces](crate::core::piece), [settings](crate::core::settings) |
| [`crate::stdlib`] | the standard features: the [features](crate::stdlib::features) that provide the commands and environments of the language, and the [presentation elements, the lowering and the backends](crate::stdlib::backends) |
| [`crate::math_passthrough`] | the package `math-passthrough`, the library's math processor, built from `stdlib`'s public items |
| [`crate::layout`] | the text layout engine ([`DocBuf`](crate::layout::DocBuf), [`print`](crate::layout::print)) used by the text backend |
| [`crate::dump`] | inspection and test tools: [projection](crate::dump::project) of trees, tables and diagnostics, the [serialized parse](crate::dump::session) of `flm dump`, [golden files](crate::dump::golden), [diagnostic assertions](crate::dump::diag); ordinary public interface behind no cargo feature |
| [`crate::techy`], [`crate::untechxt`] | the re-exported parser toolkit and Unicode-to-LaTeX encoder ([`DEFAULT_TABLE`](crate::untechxt::builtin::DEFAULT_TABLE), [`Encoder`](crate::untechxt::Encoder), [`PreambleNeeds`](crate::untechxt::preamble::PreambleNeeds); see the recipe [Spell one character as LaTeX](#spell-one-character-as-latex-and-learn-what-its-spelling-needs)) |
| [`crate::guide`] | the guide pages, this one included (documentation only) |

Layering: each module uses only the modules on levels below its own, which the test
`module_layering` of the crate checks:

```text
{model, lang} < core < dump < stdlib < math_passthrough        layout standalone
```

[`crate::model`] and [`crate::lang`] form one level: a node carries its element (the
language needs the model) and the model's fragments are typed by the language (the model
needs the language). [`crate::layout`] uses no other module of the crate. Within
[`crate::stdlib`], only the backends ([`crate::stdlib::backends`]) use the layout
engine and the Unicode-to-LaTeX encoder.

## Embedding: the everyday flow

```text
&str → Arc<FlmSource> ──parse_fragment──→ Fragment ──DocContent::place──→ Doc
registry + demands ──Plan::build / Plan::for_workflow──→ Plan   (no document in it)
Doc + Plan + Externals ──Run::new──→ Run ──execute / step──→ tables, frozen trees, diagnostics
```

Inside a run:

```text
rewrite stages (trees change) → trees frozen → compute and check stages
      → lowering stage (per backend) → emit stage → final stage (artifacts)
```

The registry and the plan hold nothing about any document: build them once and reuse
them. [`Plan::key`](crate::core::plan::Plan::key) is a cache key for a plan. [AI guide:
embedding](crate::guide::ai_guide_embedding) covers each step in depth.

### Registry and language

| item | notes |
|---|---|
| [`RegistryBuilder`](crate::core::registry::RegistryBuilder) | [`use_package`](crate::core::registry::RegistryBuilder::use_package), [`feature`](crate::core::registry::RegistryBuilder::feature), [`contribute`](crate::core::registry::RegistryBuilder::contribute) (a service value from the embedding program) |
| [`RegistryBuilder::build`](crate::core::registry::RegistryBuilder::build)`(&`[`RegistryInputs`](crate::core::registry::RegistryInputs)`)` | → `Arc<`[`FlmRegistry`](crate::core::registry::FlmRegistry)`>`, or a [`RegistryBuildError`](crate::core::registry::RegistryBuildError) |
| [`stdlib::add_features`](crate::stdlib::add_features)`(PackageEntry, `[`StdlibConfig`](crate::stdlib::StdlibConfig)`)` | the standard features added to a package, configured in Rust; [`stdlib::add_features_from_settings`](crate::stdlib::add_features_from_settings) builds them from settings written as data |
| [`FlmRegistry::lang`](crate::core::registry::FlmRegistry::lang) | the built language ([`BuiltLang`](crate::lang::BuiltLang)) to parse with; one per registry, shared across threads |
| [`FlmRegistry::build_diagnostics`](crate::core::registry::FlmRegistry::build_diagnostics) | what the build reported about the configuration (a user definition whose template does not parse); report these once per registry: a build succeeds even when they hold Errors |
| [`workflow`](crate::core::registry::FlmRegistry::workflow), [`output`](crate::core::registry::FlmRegistry::output), [`table_named`](crate::core::registry::FlmRegistry::table_named), [`has_feature`](crate::core::registry::FlmRegistry::has_feature), [`set_aside_rules`](crate::core::registry::FlmRegistry::set_aside_rules) | inspecting a finished registry by name |

[`RegistryInputs`](crate::core::registry::RegistryInputs) carries the parsing settings
(`parsing`, a [`FlmParsing`](crate::lang::FlmParsing): `comments`, `comment_prefix`
(`%%` by default), `dollar_math` (off by default)), the structural element
specifications (`structural`), the recursion guard policy (`guard`, a
[`GuardPolicy`](crate::lang::GuardPolicy)), the parse diagnostics limit
(`diagnostics_limit`), the input resolver (`input_resolver`) and `build_identity`, a
string identifying the host's own version. The parsing settings alone decide the
forbidden characters: `$` is forbidden exactly when `dollar_math` is off, and a lone `%`
unless `comments` is on and `comment_prefix` is exactly `"%"`
([`FlmParsing::percent_forbidden`](crate::lang::FlmParsing::percent_forbidden)); they are
reported as [`PercentForbidden`](crate::lang::PercentForbidden) and
[`DollarMathDisabled`](crate::lang::DollarMathDisabled).

### Parsing

- [`parse_fragment`](crate::lang::parse_fragment)`(&`[`BuiltLang`](crate::lang::BuiltLang)`, Arc<`[`FlmSource`](crate::lang::FlmSource)`>, `[`FragmentLayout`](crate::model::doc::FragmentLayout)`, &`[`ParseOptions`](crate::lang::ParseOptions)`)` → `Result<`[`Fragment`](crate::model::doc::Fragment)`, `[`FragmentError`](crate::lang::FragmentError)`>`.
- The caller builds the source. An [`FlmOrigin`](crate::lang::FlmOrigin)'s canonical path
  is the key of everything keyed by source (diagnostic labels, detection of a file that
  includes itself, a host's input-resolver tables); use
  [`FlmOrigin::none`](crate::lang::FlmOrigin::none) for an in-memory snippet.
- A parse is tolerant: a syntax problem is a diagnostic held in the fragment, and the tree
  covers the whole input. [`FragmentError`](crate::lang::FragmentError) lists the only
  ways a parse yields no tree: `NestingTooDeep` (nesting past the recursion guard),
  `Aborted` (an extension's parser broke a requirement of techy's parser: an error in the
  program), `WorkerThread` (the operating system refused a worker thread);
  [`FragmentError::diagnostic`](crate::lang::FragmentError::diagnostic) turns any of them
  into the one diagnostic to record.
- [`parse_fragment_with_state`](crate::lang::parse_fragment_with_state) starts from a
  parsing state derived with [`BuiltLang::derive_state`](crate::lang::BuiltLang::derive_state),
  for content with parsing settings of its own or a scope stack of its own.
- [`assemble`](crate::model::assemble::assemble) parses a primary file together with the
  files it includes through `\input`;
  [`assemble_with_state`](crate::model::assemble::assemble_with_state) parses the primary
  file from a derived state, and each included file under the state at its `\input`.
- A state of your own: add a scoped package with
  [`BuiltLang::scoped_package`](crate::lang::BuiltLang::scoped_package) and
  `push_provider`, or replace the stack by
  [`BuiltLang::base_scope`](crate::lang::BuiltLang::base_scope) plus the packages you
  choose (`ScopeOp::ReplaceStack`). Under such a reduced stack, tokenizer rules (groups,
  comments, mathematics delimiters, paragraph breaks) stay available, every other command
  is unknown, `\input` is hidden unless a package of the stack declares an inclusion
  macro, an argument or body is read in the scope at its command unless it declares a
  state event ([`FlmEvent`](crate::lang::FlmEvent)), and `\begin{name}` needs groups
  enabled. [`ParseOptions::standard_state`](crate::lang::ParseOptions::standard_state)
  sets the state that `StandardState` restores
  ([parsing from a state of your own](crate::guide::ai_guide_embedding#parsing-from-a-state-of-your-own)).

**The worker-thread requirement.** A worker thread is a thread that declared its stack
size where it started, with [`mark_worker_thread`](crate::lang::guard::mark_worker_thread);
every guarded run (a parse, a rewrite, an emit) must execute on one, and the library's
entry points create one, with
[`WORKER_STACK_SIZE`](crate::lang::guard::WORKER_STACK_SIZE) (64 MiB) of stack, when the
calling thread is not marked
([`on_worker_thread`](crate::lang::guard::on_worker_thread); [the recursion guard and
worker threads](crate::guide::concepts_overview#the-recursion-guard-and-worker-threads)).
The recursion guard cannot ask how large a stack is: the thread declares a
[`WorkerStack`](crate::lang::guard::WorkerStack), its size and a reserved share for what
the host runs on it outside the guarded runs, such as a JavaScript engine's stack (stated
by the host in bytes; one quarter of the size where it states none). Each guarded run gets,
as its budget, the stack that remains on the thread when it starts, less the reserved
share and a margin that the library keeps for its own unmeasured work. A host need
arrange nothing. Wrap a batch of work in `on_worker_thread` so that the inner entry
points do not each create a thread of their own. A recursive walk of a tree of your own
is limited by the recursion guard only if you build it with
[`guard::walker`](crate::lang::guard::walker) (or
[`restager`](crate::lang::guard::restager), [`recomposer`](crate::lang::guard::recomposer)).
Run such a walk inside `on_worker_thread`, so that its budget comes from a declared
stack. Call `mark_worker_thread` where a thread starts, or at the entry of a call into
the library, and declare a size of at most the stack really available below that place; a host with one
thread, such as a WebAssembly module, marks its thread in this way with the stack size it
is linked with and the reserved share its extensions need on it, which it measures
(zero without a JavaScript extension) ([A host with one thread, such as
WebAssembly](crate::guide::embedding#a-host-with-one-thread-such-as-webassembly)).

### Document

| item | notes |
|---|---|
| [`Fragment`](crate::model::doc::Fragment) | one parse: [`tree`](crate::model::doc::Fragment::tree), [`source`](crate::model::doc::Fragment::source), [`diags`](crate::model::doc::Fragment::diags), [`layout`](crate::model::doc::Fragment::layout); shared as `Arc`, its identity is the pointer |
| [`DocContent::place`](crate::model::doc::DocContent::place) | adds a tree to the arena *and* to the traversal list → [`TreeId`](crate::model::addr::TreeId) |
| [`DocContent::add_tree`](crate::model::doc::DocContent::add_tree) | arena only, for a tree reached through a placing node |
| [`DocContent::resolve`](crate::model::doc::DocContent::resolve) | makes a node place another tree (a heading input uses it, and `make_doc` for a tree placed at a site) |
| [`DocContent::walk`](crate::model::doc::DocContent::walk) | document order, the only definition of it ([`walk_nodes`](crate::model::doc::DocContent::walk_nodes), [`walk_trees`](crate::model::doc::DocContent::walk_trees)) |
| [`make_doc`](crate::core::assembly::make_doc)`(content, options, &registry)` | the only way to make a [`Doc`](crate::model::doc::Doc): the content, the option values bound on the document (its metadata, [`DocMeta`](crate::stdlib::features::metadata::DocMeta), and its [`NumberingOptions`](crate::stdlib::features::numbering::NumberingOptions)), and the trees that the registry's assembly stages add; pass the registry of the plans that run the document |
| [`AssemblyStage`](crate::core::assembly::AssemblyStage) | a stage of a feature ([`FeatureBuilder::assembly_stage`](crate::core::registry::FeatureBuilder::assembly_stage)) that `make_doc` runs, before any run: adds finished fragments before or after the author's trees ([`Position`](crate::core::assembly::Position)) or at a site, a use of a placing command in an author's tree ([`crate::stdlib::placing`]); its diagnostics stay in [`Doc::assembly_diags`](crate::model::doc::Doc::assembly_diags), reported by every run ([making a document](crate::guide::document_model#making-a-document)) |

### Plan

| item | notes |
|---|---|
| [`PlanRequest`](crate::core::plan::PlanRequest) | five fields, nothing else decides a plan: `demands`, `prefer`, `lowering`, `unsupported`, `render_options`; a sixth, `workflow`, names the workflow it was made from, for the messages only (not in the plan key) |
| [`Plan::for_workflow`](crate::core::plan::Plan::for_workflow)`(&registry, name, &`[`Overrides`](crate::core::plan::Overrides)`)` | the usual call: a registered workflow, adjusted |
| [`Plan::build`](crate::core::plan::Plan::build)`(&registry, &request)` | → a plan, or a [`PlanError`](crate::core::plan::PlanError) |
| [`workflow_request`](crate::core::plan::workflow_request) | the plan request a workflow makes, to inspect or adjust |
| [`stage_names`](crate::core::plan::Plan::stage_names), [`rewrite_names`](crate::core::plan::Plan::rewrite_names), [`batch_names`](crate::core::plan::Plan::batch_names), [`active_backends`](crate::core::plan::Plan::active_backends), [`externals`](crate::core::plan::Plan::externals), [`warnings`](crate::core::plan::Plan::warnings), [`excluded`](crate::core::plan::Plan::excluded), [`render`](crate::core::plan::Plan::render) | reading a plan back ([AI guide: pipeline](crate::guide::ai_guide_pipeline)) |

### Run

| item | notes |
|---|---|
| [`Run::new`](crate::core::run::Run::new)`(Arc<Doc>, Arc<Plan>, `[`Externals`](crate::core::run::Externals)`)` | checks the inputs and resolves option values; executes nothing. Its failures are [`RunError`](crate::core::run::RunError)s, never statements about the document |
| [`Run::execute`](crate::core::run::Run::execute), [`Run::step`](crate::core::run::Run::step) | to the end, or one batch ([`Step`](crate::core::run::Step)); stepping changes when work happens, never what is computed. `execute` and [`Run::outcome`](crate::core::run::Run::outcome) give [`RunOutcome`](crate::core::run::RunOutcome): `Finished`, `HaltedAtGate`, `Cancelled` |
| [`Run::with_progress`](crate::core::run::Run::with_progress)`(Scope)` | before the first step: the run declares `flm.run.rewrites` and one row per scheduled stage under the scope, and reads the cancellation; a cancelled step is discarded whole ([following a build](crate::guide::embedding#following-a-build)) |
| [`RunOptions`](crate::core::run::RunOptions) | `sequential`, `continue_with_errors`, `max_diagnostics` |
| [`Run::table`](crate::core::run::Run::table) | typed read of any table of the registry; `Ok(None)` means no scheduled stage writes it |
| [`Run::frozen_tree`](crate::core::run::Run::frozen_tree), [`frozen_trees`](crate::core::run::Run::frozen_trees), [`tree_order`](crate::core::run::Run::tree_order), [`computed`](crate::core::run::Run::computed) | the trees the stages read, and the whole store |
| [`Run::diagnostics`](crate::core::run::Run::diagnostics) | a [`DiagnosticsView`](crate::core::run::DiagnosticsView): each fragment's parse diagnostics (once per fragment), then the stages'; [`pipeline_diagnostics`](crate::core::run::Run::pipeline_diagnostics) holds the stages' alone |
| [`Run::stamp`](crate::core::run::Run::stamp), [`Externals::install`](crate::core::run::Externals::install), [`Externals::install_unstamped`](crate::core::run::Externals::install_unstamped) | external tables, and the [`Stamp`](crate::core::run::Stamp) (the registry's identity, the rewrite stages that ran and a digest of the option values they read) with which `Run::new` refuses data computed under different rewrites ([AI guide: pipeline](crate::guide::ai_guide_pipeline#external-tables)) |

### Reading the outputs and the diagnostics

- **Text**: [`TEXT_OUTPUT`](crate::stdlib::backends::text::TEXT_OUTPUT)
  (`flm.output.text`) holds a [`TextOutput`](crate::stdlib::backends::text::TextOutput):
  the printed `text`, its position marks
  ([`marks`](crate::stdlib::backends::text::TextOutput::marks),
  [`TextMark`](crate::stdlib::backends::text::TextMark): which byte and line/column
  range each lowered node produced; [`slice`](crate::stdlib::backends::text::TextOutput::slice),
  [`marks_at`](crate::stdlib::backends::text::TextOutput::marks_at)) and its style marks
  ([`styles`](crate::stdlib::backends::text::TextOutput::styles),
  [`TextStyleMark`](crate::stdlib::backends::text::TextStyleMark): which ranges are a
  heading's title or the rule under it, a styled span, a link's content, verbatim content,
  a table's frame or the rule lines of a `flm.pres.text.ruled` node (style `rule`, such as
  around the document's title), recorded inside
  pieces too; [`style_slice`](crate::stdlib::backends::text::TextOutput::style_slice);
  [Style marks](crate::guide::rendering#style-marks-what-plain-text-could-not-show)). Read
  it for text with positions, or to show the styles in a medium that can.
  [`TEXT_DOCUMENT`](crate::stdlib::backends::text::TEXT_DOCUMENT)
  (`flm.output.text.document`) holds the artifact set, whose entry artifact is
  `text:document`, media type `text/plain`.
- **HTML**: [`DOCUMENT`](crate::stdlib::backends::html::DOCUMENT)
  (`flm.output.html.document`) holds the page, `html:document`, `text/html`;
  [`OUTPUT_TABLE`](crate::stdlib::backends::html::OUTPUT_TABLE) (`flm.output.html`)
  holds each tree's HTML and the style and script definitions it requires, for a host
  that assembles its own page.
- **Rendered LaTeX**: [`DOCUMENT`](crate::stdlib::backends::latex_rendered::DOCUMENT)
  (`flm.output.latex-rendered.document`) holds the document (`latex-rendered:document`, a
  complete `article` document under the backend's own final stage) and always its style
  file (`latex-rendered:<stem>.<hash>`, extension `sty`, media type `application/x-latex`;
  [`style_artifact`](crate::stdlib::backends::latex_rendered::style_artifact) finds it),
  then the image copies of
  [`ARTIFACTS`](crate::stdlib::backends::latex_rendered::ARTIFACTS); the style file is
  also alone in [`STYLE_FILE`](crate::stdlib::backends::latex_rendered::STYLE_FILE), and
  each tree's LaTeX with its requirements in
  [`OUTPUT_TABLE`](crate::stdlib::backends::latex_rendered::OUTPUT_TABLE)
  (`flm.output.latex-rendered`).
- **Recomposed LaTeX**: [`DOCUMENT`](crate::stdlib::backends::latex_recomposed::DOCUMENT)
  (`flm.output.latex-recomposed.document`) holds the LaTeX document
  (`latex-recomposed:document`) and, where needed, its style file
  (`latex-recomposed:<stem>.<hash>`, extension `sty`, media type `application/x-latex`;
  [`style_artifact`](crate::stdlib::backends::latex_recomposed::style_artifact) finds
  it). Its fixed path is what the host's naming service gives
  (`paper-flmrecomposed.1a2b3c4d.sty` under the `flm` program's `-o paper.tex`), else
  `<stem>.<hash>.sty`; the package name is that path without `.sty`.
- **Artifacts** are identified by [`ArtifactId`](crate::core::artifact::ArtifactId)
  (producer and name), never by a path; a host maps identities to paths with an
  [`ArtifactNamer`](crate::core::artifact::ArtifactNamer), which `flm-core` declares and
  does not implement. `url_of(&ArtifactRef, &NamingScope)`: the artifact (identity, entry
  role, media type, extension, output) and the command's outputs with their extensions;
  an artifact may carry its extension (`Artifact::extension`).
- **Diagnostics**: a [`FlmDiagnostic`](crate::lang::FlmDiagnostic) has a
  [`Severity`](crate::techy::error::Severity), a span and a typed condition with a dotted
  identifier (`flm.refs.unresolved`). **The identifier and the condition's data are
  stable; the message text is not**: match identifiers, never text.
  [`crate::dump::diag`] selects diagnostics by identifier in tests.

### The dump projection

[`crate::dump::project`] renders a tree, a node, a table or a diagnostic as a serialized
value in a vocabulary this library owns (`elem`, `chars`, `args`, `children`, `body`,
`payload`, spans as `line:col` on request; a table shows a node as
`ELEMENT@LINE:COL tree#N/NODE`, a description and the node's address). It is one-way: it
shows no parsing states and cannot be read back.
[`project_tree`](crate::dump::project::project_tree),
[`Projector`](crate::dump::project::Projector) (reuse one for several projections),
[`Table::project`](crate::core::data::table::Table::project),
[`to_json_pretty`](crate::dump::to_json_pretty). The lossless counterpart is
[`crate::dump::session`], techy's own serialization, which can be read back.

## The standard features

[`crate::stdlib`] holds thirty-three features, which
[`stdlib::add_features`](crate::stdlib::add_features) adds to a package, configured by
[`StdlibConfig`](crate::stdlib::StdlibConfig) (one field per feature that takes a
configuration; fixed when the registry is built). Each module's documentation states
what the feature declares, what it becomes on each backend, and its conditions.

### The features

| # | feature | what it provides | configuration |
|---|---|---|---|
| 1 | `textstyles` | `\emph` `\textbf` `\textit` `\texttt`: element type `flm.textstyle`, one value per command ([`textstyles`](crate::stdlib::features::textstyles)) | — |
| 2 | `literals` | the nine literal characters (`flm.literal`) and `\@` (`flm.sentence-spacing`) ([`literals`](crate::stdlib::features::literals)) | — |
| 3 | `blocks` | the block-structure rewrite `flm.blocks.structure` (table and capability `flm.blocks.structured`, the default refinement of `flm.blocks`), the rewrite `flm.blocks.raw` (the trees as parsed), the tree-contract check `flm.blocks.check-contract` ([`blocks`](crate::stdlib::features::blocks)) | [`BlocksConfig`](crate::lang::rewrites::blocks::BlocksConfig): the typographic substitutions |
| 4 | `index` | the element index `flm.element-index`, written by `flm.index.build` ([`index`](crate::stdlib::features::index)) | — |
| 5 | `refpoints` | the table of every reference point, `flm.refpoints`, written by `flm.refpoints.scan` ([`refpoints`](crate::stdlib::features::refpoints)) | — |
| 6 | `numbering` | five service slots (counters, counter styles, within-joiners, number writers, parent sets), the counting stage `flm.numbering.number` and the table `flm.counters`, the document option [`NumberingOptions`](crate::stdlib::features::numbering::NumberingOptions) ([`numbering`](crate::stdlib::features::numbering); [the numbering guide](crate::guide::numbering)) | [`NumberingConfig`](crate::stdlib::features::numbering::NumberingConfig): counter styles that replace declared ones by name |
| 7 | `math` | `\(…\)`, `\[…\]`, the six display environments (`flm.math.environment`), their scoped package `flm.math.lines`, the text commands of math mode (`flm.math.text`), `\ensuremath` in both modes (`flm.math.ensuremath`: in text an inline formula, inside a formula its argument), `\eqref`, the counter `flm.math.equation`, the capability `flm.math.content` (declared; a processing feature provides it and adds its check to `flm.validated`), the capability `flm.math.rendered` (declared, no provider), the library of plain functions processing features build their rules with; one rule on a formula, the rule of last resort of `flm.math.environment` (`flm.math.environment.lower.default`, never a default: the Error `flm.math.unprocessed` where no processing feature lowers the environment) ([`math`](crate::stdlib::features::math)) | [`MathConfig`](crate::stdlib::features::math::MathConfig): whether equations are numbered (yes) |
| 8 | `refs` | `\label` (scoped package `flm.refs.label`), `\ref` (`flm.ref`), `\hyperref` (`flm.hyperref`); stages `flm.refs.identify-labels`, `flm.refs.identify-targets` (the standard rule for the identities of labels, replaceable by a feature), `flm.refs.place-targets`, `flm.refs.scan`, `flm.refs.anchors`, `flm.refs.resolve`, `flm.refs.check-labels`, the safe labels of the recomposed LaTeX; tables `flm.refs.label-identities`, `flm.refs.target-identities`, `flm.refs.target-places`, `flm.labels`, `flm.anchors`, `flm.refs.targets`, `flm.refs.resolutions`, the external table `flm.refs.external-index` ([`refs`](crate::stdlib::features::refs)) | [`RefsConfig`](crate::stdlib::features::refs::RefsConfig): the texts joining several targets |
| 9 | `headings` | the heading kinds and commands, element `flm.heading`, counters `flm.headings.<kind>` in the parent set `flm.headings.levels`, the table `flm.headings.effective-settings` ([`headings`](crate::stdlib::features::headings)) | [`HeadingsConfig`](crate::stdlib::features::headings::HeadingsConfig): kinds, commands, numbering depth (none), run-in levels (none) |
| 10 | `verbatim` | the three verbatim macros (`flm.verbatim.macro`) and two environments (`flm.verbatim.environment`) ([`verbatim`](crate::stdlib::features::verbatim)) | — |
| 11 | `lists` | the list environments (`flm.lists.list`), `\item` in the scoped package `flm.lists.items`, counters `flm.lists.<kind>` ([`lists`](crate::stdlib::features::lists)) | [`ListsConfig`](crate::stdlib::features::lists::ListsConfig): `itemize`, `enumerate`, `description` |
| 12 | `xnotes` | the xnote kinds (`flm.xnotes.xnote`, one value per kind), the service slot `flm.xnotes.kinds`, the stage `flm.xnotes.collect` and table `flm.xnotes`, the table `flm.xnotes.effective-settings`, per listed kind the piece `flm.xnotes.list.<kind>`, `\printxnotes[kinds]` where `print_command` is on ([`xnotes`](crate::stdlib::features::xnotes)) | [`XnotesConfig`](crate::stdlib::features::xnotes::XnotesConfig): one kind, `footnote`, its list's heading `Footnotes` of the heading kind `backmatter`; `print_command` off |
| 13 | `href` | `\href`, `\url`, `\email`: element `flm.href.link` ([`href`](crate::stdlib::features::href)) | — |
| 14 | `defterm` | the `defterm` environment (`flm.defterm`), `\term` (`flm.term`), `\aliasterm` ([`defterm`](crate::stdlib::features::defterm)) | [`DeftermConfig`](crate::stdlib::features::defterm::DeftermConfig): the lead-in template, `#{term}: ` |
| 15 | `theorems` | the theorem environments (`flm.theorems.theorem`, one value per kind), the check `flm.theorems.check-proofs` ([`theorems`](crate::stdlib::features::theorems)) | [`TheoremsConfig`](crate::stdlib::features::theorems::TheoremsConfig): classes and kinds (eight by default; `simpleset` six, `richset` thirteen) |
| 16 | `quote` | the quote environments (`flm.quote`) and their quotation-section commands (`flm.quote.section`) ([`quote`](crate::stdlib::features::quote)) | [`QuoteConfig`](crate::stdlib::features::quote::QuoteConfig): `quote`, `blockquote`, `address` |
| 17 | `annotations` | one command per annotator (`flm.annotations.annotation`), block-transparent ([`annotations`](crate::stdlib::features::annotations)) | [`AnnotationsConfig`](crate::stdlib::features::annotations::AnnotationsConfig): no annotator |
| 18 | `graphics` | `\includegraphics` (`flm.graphics.image`, in the scoped package `flm.graphics.includegraphics`), the service slots `flm.graphics.resolver`, `flm.graphics.inspector`, `flm.graphics.converters`, the stage `flm.graphics.inspect` (table `flm.graphics.info`), one publish stage per backend ([`graphics`](crate::stdlib::features::graphics)) | [`GraphicsConfig`](crate::stdlib::features::graphics::GraphicsConfig): `global` (off) |
| 19 | `floats` | the float types (`flm.floats.float`, one value per type), the fields package `flm.floats.fields`, the service slots `flm.floats.types` and `flm.floats.content` ([`floats`](crate::stdlib::features::floats)) | [`FloatsConfig`](crate::stdlib::features::floats::FloatsConfig): `figure`, `table` |
| 20 | `cells` | the `cells` environment (`flm.cells.cells`) and its body commands, the service slot of cell styles `flm.cells.styles` ([`cells`](crate::stdlib::features::cells)) | [`CellsConfig`](crate::stdlib::features::cells::CellsConfig): `global` (off) |
| 21 | `citations` | `\cite` (`flm.citations.cite`), `\R` (`flm.citations.refcite`), the service slot of citation providers `flm.citations.providers`, stages `flm.citations.collect`, `flm.citations.retrieve`, `flm.citations.check`, the piece `flm.citations.bibliography`, `\printbibliography` where `print_command` is on ([`citations`](crate::stdlib::features::citations)) | [`CitationsConfig`](crate::stdlib::features::citations::CitationsConfig): placement (listed), mark form (bracketed), the citation counter style, the heading above the list (`References`, heading kind `backmatter`); `print_command` off |
| 22 | `input` | `\input` (`flm.input`) and the rewrite `flm.input.splice` ([`input`](crate::stdlib::features::input)) | — |
| 23 | `userdefs` | every user definition as an element, the rewrites `flm.userdefs.expand-always` and `flm.userdefs.expand`, the capability `flm.userdefs` refined by `flm.userdefs.expanded` (default) and `flm.userdefs.kept`, the rules for kept use sites ([`userdefs`](crate::stdlib::features::userdefs)) | [`UserdefsConfig`](crate::stdlib::features::userdefs::UserdefsConfig): the definitions, the expansion depth limit |
| 24 | `lowering` | the lowering stage of every backend, the rules of the structural elements, the service slots `flm.artifacts.namer` and `flm.output.regions` ([`lowering`](crate::stdlib::backends::lowering)) | — |
| 25 | `metadata` | the document option [`DocMeta`](crate::stdlib::features::metadata::DocMeta); the declared fields (slot `flm.metadata.fields`, [`declare_field`](crate::stdlib::features::metadata::declare_field), setting `fields`); the stage `flm.metadata.parse` writing the table of parsed texts `flm.metadata.parsed` ([`ParsedMetadata`](crate::stdlib::features::metadata::ParsedMetadata)); one piece `flm.metadata.NAME` per entry of the setting `pieces` (an FLM template with placeholders `#{path}`, [`template_pieces`](crate::stdlib::features::metadata::template_pieces)); the default entries of `fields` and of `pieces`: `title`, `author`, `date`, `abstract`; the value node `flm.metadata.value` at a placeholder of a field that admits a list or a map ([`value_node`](crate::stdlib::features::metadata::value_node)); the commands `\metadata{path}` ([`show`](crate::stdlib::features::metadata::show)) and `\authorbylines{#{path}}`, for a piece's content only ([`bylines`](crate::stdlib::features::metadata::bylines)); the HTML stylesheet `flm.metadata.style` ([`metadata`](crate::stdlib::features::metadata)) | [`MetadataConfig`](crate::stdlib::features::metadata::MetadataConfig) |
| 26 | `toc` | the table of contents: the table `flm.toc.entries` and the piece `flm.toc` (a tree of the document, off by default, placed before the content), whose list the stage `flm.toc.build` writes; the marker `flm.toc.marker`, the node of the piece's tree; the three synthesized elements `flm.toc`, `flm.toc.list`, `flm.toc.entry`; the rules of the four on every backend (on `latex-recomposed` they write nothing): the rule `flm.toc.lower.default` of `flm.toc` writes the title, then the entries, and the alternative `flm.toc.lower.untitled` ([`UNTITLED_RULE`](crate::stdlib::features::toc::UNTITLED_RULE), never the default) the entries alone; the HTML stylesheet `flm.toc.style`, the option [`TocOptions`](crate::stdlib::features::toc::TocOptions) ([`toc`](crate::stdlib::features::toc)) | [`TocConfig`](crate::stdlib::features::toc::TocConfig): the four settings of its heading (title `Contents`, heading kind `backmatter`) |
| 27 | `pieces` | the service slot `flm.pieces` and the render option [`PiecesRenderOptions`](crate::stdlib::backends::pieces::PiecesRenderOptions); the assembly stage `flm.pieces.add-trees`, which adds the own tree of each piece that is a tree of the document, or places it at a command of the slot `flm.pieces.commands`; the stage `flm.pieces.find-trees` and its table `flm.pieces.trees`; each backend's pieces stage ([`pieces`](crate::stdlib::backends::pieces)) | — |
| 28 | `text` | the text backend, its two construct elements `flm.pres.text.flush-right` and `flm.pres.text.ruled` ([`construct`](crate::stdlib::backends::text::construct)), the `text` output and workflow ([`text`](crate::stdlib::backends::text)) | — |
| 29 | `latex` | the LaTeX family: construct elements (`flm.pres.latex.macro`, `.environment`, `.raw`, `.definition`), escaping, the sink through which an emitter writes LaTeX ([`LatexSink`](crate::stdlib::backends::latex::LatexSink)), the service slots of package requests `flm.latex.packages` and definition pieces `flm.latex.preamble`, the style file; no backend ([`latex`](crate::stdlib::backends::latex)) | — |
| 30 | `latex-recomposed` | the backend that writes the document back as LaTeX source, over the raw tree, with its output and workflow ([`latex_recomposed`](crate::stdlib::backends::latex_recomposed)) | — |
| 31 | `latex-rendered` | the backend that writes resolved LaTeX for LuaLaTeX, over the structured tree, through the contract of `\flmx…` commands ([`contract`](crate::stdlib::backends::latex_rendered::contract)); its nine definition pieces `flm.latex.def.flmx.*`, its output and workflow ([`latex_rendered`](crate::stdlib::backends::latex_rendered)) | — |
| 32 | `html` | the HTML backend, the construct element `flm.pres.html.tag`, the HTML contract ([`CONVENTIONS`](crate::stdlib::backends::html::CONVENTIONS)), the table `flm.html.effective-settings`, the `html` output and workflow ([`html`](crate::stdlib::backends::html)) | — |
| 33 | `check` | the collection `flm.validated` and the `check` workflow ([`check_feature`](crate::stdlib::check_feature)) | — |

The standard features process no mathematics. A registry that renders formulas holds one
*math processor*, a package beside them whose feature processes the formulas and adds its check
to `flm.validated`; with none, a document without formulas renders without error and a
render reports each formula as the Error `flm.math.unprocessed` (the rules of last resort
of `flm.math` and `flm.math.environment`), and two are an error. The library's math
processor is the package `math-passthrough`
([`math_passthrough::package`](crate::math_passthrough::package)), one feature that uses
`stdlib`'s public items: the fallbacks of math mode and their element
`flm.math-passthrough.opaque` (an unknown command kept as written, no report), the check
`flm.math-passthrough.check` (provides `flm.math.content`, which the feature adds to
`flm.validated`; reports `flm.math-passthrough.empty-line`), the rules of `flm.math` and
`flm.math.environment` on
every backend, with rules of their own for the recomposed LaTeX, staging
`flm.pres.math-passthrough` (the source for MathJax in the browser on `html`)
([`math_passthrough`](crate::math_passthrough)). The extension `math-mathjax` is another
math processor, the `flm` program's default (not guaranteed to stay the default). A
document chooses its processor with `flm.math` in its front matter: a name `NAME` for the
package `math-NAME` (`mathjax`, `passthrough`), or `false` for none; the host's default is
`Request::default_math`, which `flm-host` leaves at no processor.

Facts that cross features:

- **Mistakes found at lowering are not reported by `check`**: the lists, floats, cells,
  citations' mark rules and graphics options are read when a backend lowers them.
- **A feature that is not registered does not make the others fail**: a feature's rules
  for another feature's backend or elements are declared through peer declarations and
  set aside when that feature is not registered; a feature that reads another's table
  optionally renders without it (a term link without `refs` is its text; numbered lists
  without `numbering` report `flm.lists.no-numbering`).
- **The recomposed LaTeX works on the raw tree** (`flm.blocks.raw`) and writes back what
  the author wrote, leaving numbering and cross-references to LaTeX through LaTeX hooks;
  a `per-plan` user definition is kept and written as a call, with its definition in the
  style file ([`userdefs::kept`](crate::stdlib::features::userdefs::kept)).

### Workflows

A workflow ([`WorkflowDef`](crate::core::registry::WorkflowDef)) is a named set of
demands together with the choices that go with them.

| name | demands |
|---|---|
| `text` ([`text::WORKFLOW`](crate::stdlib::backends::text::WORKFLOW)) | the `text` output and the collection [`VALIDATED`](crate::stdlib::VALIDATED) |
| `latex-recomposed` ([`latex_recomposed::WORKFLOW`](crate::stdlib::backends::latex_recomposed::WORKFLOW)) | the `latex-recomposed` output and `VALIDATED`; its rules need raw trees, so it never shares a plan with `text`, `html` or `latex-rendered`, whose rules need structured trees |
| `latex-rendered` ([`latex_rendered::WORKFLOW`](crate::stdlib::backends::latex_rendered::WORKFLOW)) | the `latex-rendered` output and `VALIDATED`; it shares a plan with `text` and `html` |
| `html` ([`html::WORKFLOW`](crate::stdlib::backends::html::WORKFLOW)) | the `html` output and `VALIDATED` |
| `check` ([`CHECK_WORKFLOW`](crate::stdlib::CHECK_WORKFLOW)) | `VALIDATED` (`flm.validated`) alone: every check of the registry, no output |

Every workflow demands `VALIDATED`, so a render runs the checks that `check` runs, over
the document's trees. One severity differs: an unresolved reference is a Warning under
`check` and an Error under a render (unless
[`RefsRenderOptions`](crate::stdlib::features::refs::RefsRenderOptions) allows it). A
registry that holds a standard backend feature must also hold
[`check_feature`](crate::stdlib::check_feature), which declares the collection; otherwise
the registry build fails with an error that gives the backend's workflow and the missing
`flm.validated`. The
`flm` program adds the workflows `bibtex` and `csl-json` (exports of the cited works'
records).

### Outputs

| output | table | artifacts |
|---|---|---|
| `text` | `flm.output.text.document` ([`TEXT_DOCUMENT`](crate::stdlib::backends::text::TEXT_DOCUMENT)) | `text:document`, `text/plain` |
| `html` | `flm.output.html.document` ([`DOCUMENT`](crate::stdlib::backends::html::DOCUMENT)) | `html:document`, `text/html` (a complete page), then every artifact of [`flm.output.html.artifacts`](crate::stdlib::backends::html::ARTIFACTS) (copies of images, written by the `graphics` feature's publish stage) |
| `latex-rendered` | `flm.output.latex-rendered.document` ([`DOCUMENT`](crate::stdlib::backends::latex_rendered::DOCUMENT)) | `latex-rendered:document` (a complete `article` document), the style file `latex-rendered:<stem>.<hash>` (always; path from the naming service, else `<stem>.<hash>.sty`), copies of images from `flm.output.latex-rendered.artifacts` |
| `latex-recomposed` | `flm.output.latex-recomposed.document` ([`DOCUMENT`](crate::stdlib::backends::latex_recomposed::DOCUMENT)) | `latex-recomposed:document`, the style file `latex-recomposed:<stem>.<hash>` (path from the naming service, else `<stem>.<hash>.sty`; also in [`flm.output.latex-recomposed.style`](crate::stdlib::backends::latex_recomposed::STYLE_FILE)), copies of images from `flm.output.latex-recomposed.artifacts` |

Each backend writes its output regions into `flm.output.<backend>.regions` and
contributes a [`RegionsOutput`](crate::core::region::RegionsOutput) to the service slot
`flm.output.regions`, so that a host can assemble the entry artifact itself (the `flm`
program does, through a compose template).
[`ArtifactSet::insert_entry_with`](crate::core::artifact::ArtifactSet::insert_entry_with)
merges the artifact tables of a regions output beside the entry artifact, drops an
artifact equal to one already held, and reports each violation as an Error
(`flm.artifacts.duplicate`, `flm.artifacts.second-entry`).

### Rendering in brief

Lowering, emitting and assembling are three ordinary stages per backend ([backends,
lowering, and outputs](crate::guide::concepts_overview#backends-lowering-and-outputs);
[Rendering](crate::guide::rendering)): the [lowering
stage](crate::stdlib::backends::lowering::LoweringStage) rewrites each frozen tree into a
presentation tree built from the elements every backend shares
([`crate::stdlib::backends::pres`]) and stores it in `flm.lowered.<backend>`; the emit
stage (text: [`TextEmitStage`](crate::stdlib::backends::text::TextEmitStage)) walks
those trees and writes the output; the final stage (text:
[`TextFinalStage`](crate::stdlib::backends::text::TextFinalStage)) publishes the artifact
set. A lowering rule ([`LoweringRule`](crate::core::lowering::LoweringRule)) is written
for an element, not for a backend; one rule may serve every backend. The emit stage
writes the trees of the document's content; the backend's pieces stage
([`PiecesStage`](crate::stdlib::backends::pieces::PiecesStage)) writes
`flm.lowered.<backend>.pieces`, lowering each placed piece that is a value with the same
rules ([`lower_value`](crate::stdlib::backends::lowering::lower_value)) and taking each
placed piece's own tree from `flm.lowered.<backend>`, and the backend writes each entry at
its place. A value with no content, an own tree that lowered to nothing and a piece
placed by the author with a command (`\printxnotes`, `\printbibliography`; written at the
command as part of the content) have no entry and no region. A tree that an own tree
places (a list or a heading input placed in a listed xnote's content) is written inside
that piece on the text, HTML and rendered-LaTeX outputs, and nowhere when the render leaves
the piece out ([`trees_placed_in_pieces`](crate::stdlib::backends::pieces::trees_placed_in_pieces));
a value places no tree (`flm.text.piece-placement`, `flm.html.piece-placement`,
`flm.latex-rendered.piece-placement`). A render that leaves out a
value does not build it. An own tree is lowered in every render, so its list (the table of
contents included) is built and its problems are reported, except on the recomposed LaTeX:
there the rules of the markers read no table and write nothing, so no list is built, and
neither a list nor its heading is written, also where the author placed the list with a
command. A piece that cannot be lowered (for example a value holding a labeled reference
point) is left out and reported (`flm.pieces.lowering-failed`). Inside a value, a reference
point has no anchor (unreported); a numbered one that copies no point of the document is the
Error `flm.numbering.outside-document` and an xnote `flm.xnotes.outside-document`, on the
HTML, text and rendered-LaTeX outputs; the recomposed LaTeX writes them as LaTeX commands,
LaTeX numbers them, and nothing is reported ([reading tables inside a
value](crate::guide::rendering#pieces)). The text backend's emitter
builds a [layout document](crate::layout::DocBuf) and [`print`](crate::layout::print)s it
at the requested width.

### Tables of the standard features

| table | holds |
|---|---|
| `flm.input.spliced`, `flm.userdefs.always-expanded`, `flm.userdefs.expanded`, `flm.blocks.structured` | the trees after each rewrite |
| `flm.element-index` ([`ELEMENT_INDEX`](crate::stdlib::features::index::ELEMENT_INDEX)) | per tree, the nodes and their elements |
| [`flm.refpoints`](crate::stdlib::features::refpoints::REFPOINTS) | every reference point, read in document order with [`in_document_order`](crate::stdlib::features::refpoints::RefPoints::in_document_order) |
| [`flm.counters`](crate::stdlib::features::numbering::COUNTERS) | per reference point, its counter value, or nothing for a point the document does not number, and the place where it is written (its node's span and its index), through which a copy shown again shows the number of what it copies ([`own_number`](crate::stdlib::features::numbering::own_number), which reports a numbered node of a value that copies nothing of the document) |
| [`flm.metadata.parsed`](crate::stdlib::features::metadata::PARSED) | the metadata as data, and from the path of each text that a declared field marks `markup` to its parsed tree ([`ParsedMetadata`](crate::stdlib::features::metadata::ParsedMetadata): `value_at`, `text`, `content`); written by `flm.metadata.parse` |
| [`flm.refs.label-identities`](crate::stdlib::features::refs::LABEL_IDENTITIES), [`flm.refs.target-identities`](crate::stdlib::features::refs::TARGET_IDENTITIES), [`flm.refs.target-places`](crate::stdlib::features::refs::TARGET_PLACES) | the [`LabelIdentity`](crate::stdlib::features::refs::LabelIdentity) of each label of each reference point and of each reference's target (two labels are the same when their identities are equal; by default, the label as written); the targets' identities by the place where each is written, for references in copied content. Another rule: [a rule for the identities of labels](crate::guide::extending#a-rule-for-the-identities-of-labels) |
| [`flm.labels`](crate::stdlib::features::refs::LABELS), [`flm.anchors`](crate::stdlib::features::refs::ANCHORS), [`flm.refs.targets`](crate::stdlib::features::refs::REF_TARGETS), [`flm.refs.resolutions`](crate::stdlib::features::refs::REF_RESOLUTIONS) | the label index (from [`LabelIdentity`](crate::stdlib::features::refs::LabelIdentity) to reference point, with duplicates and refused labels), the anchors, the reference targets (document scope), the resolved references |
| [`flm.refs.external-index`](crate::stdlib::features::refs::EXTERNAL_INDEX) | external: the labels of other documents, installed by the caller |
| [`flm.labels.safe`](crate::stdlib::features::refs::SAFE_LABELS), [`flm.labels.safe.value`](crate::stdlib::features::refs::VALUE_SAFE_LABELS) | the safe labels (`ref1`, `ref2`, … in order of first mention) of the recomposed LaTeX, one per identity, and what is written for each label and each target; the same for the references of a synthesized value, with the value names (`ref-v1`, …) of targets that the document does not mention |
| [`flm.xnotes`](crate::stdlib::features::xnotes::XNOTES), `flm.xnotes.list.<kind>` | per xnote kind, each xnote's reference point, mark point and content; each listed kind's piece |
| [`flm.toc.entries`](crate::stdlib::features::toc::ENTRIES), `flm.toc` | the listed headings in document order, each with its level, its first reference point and the content its entry shows (no number, no anchor); the table-of-contents piece |
| [`flm.html.effective-settings`](crate::stdlib::backends::html::EFFECTIVE_SETTINGS), [`flm.headings.effective-settings`](crate::stdlib::features::headings::EFFECTIVE_SETTINGS), [`flm.xnotes.effective-settings`](crate::stdlib::features::xnotes::EFFECTIVE_SETTINGS) | settings in effect, for the compose templates that depend on them, in the form in which a source writes them: `root_heading_level`; `headings.<kind>.level`; `kinds.<kind>.placement` (contributed kinds included). Each table contains these settings alone |
| [`flm.citations.keys`](crate::stdlib::features::citations::KEYS), [`flm.citations`](crate::stdlib::features::citations::CITATIONS), [`flm.citations.entries`](crate::stdlib::features::citations::ENTRIES), `flm.citations.bibliography` | the cited keys in order of first citation, the numbered works, the citation entries, the bibliography piece |
| [`flm.graphics.info`](crate::stdlib::features::graphics::INFO), `flm.graphics.published.<backend>` | what is known about each image; how each backend refers to it, written by the backend's standard publish stage or by a host stage that the plan prefers in its place ([a publish stage of your own](crate::stdlib::features::graphics::publish#a-publish-stage-of-your-own)) |
| [`flm.pieces.trees`](crate::stdlib::backends::pieces::TREES) | per tree whose top level holds nodes of piece elements, the pieces of those nodes ([`pieces_of_tree`](crate::stdlib::backends::pieces::pieces_of_tree)): the own trees of the pieces and the trees placed at a command ([`own_trees`](crate::stdlib::backends::pieces::own_trees), [`content_trees`](crate::stdlib::backends::pieces::content_trees)) |
| `flm.lowered.<backend>` ([`lowered_table`](crate::stdlib::backends::lowering::lowered_table)), `flm.lowered.<backend>.pieces` ([`lowered_pieces_table`](crate::stdlib::backends::pieces::lowered_pieces_table)) | the presentation trees, and the placed pieces lowered |
| `flm.output.text`, `flm.output.text.regions`, `flm.output.text.document` | the printed text with its position marks and style marks, the text's output regions, the artifact set |
| [`flm.output.html`](crate::stdlib::backends::html::OUTPUT_TABLE), [`flm.output.html.pieces`](crate::stdlib::backends::html::PIECES_TABLE), [`flm.html.definitions`](crate::stdlib::backends::html::DEFINITIONS_TABLE), `flm.output.html.regions`, `flm.output.html.document`, `flm.output.html.artifacts` | each tree's HTML and the definitions it requires; each placed piece's HTML; every style and script definition the page requires, once each, with its delivery; the regions; the artifact set; the copies of images |
| [`flm.output.latex-rendered`](crate::stdlib::backends::latex_rendered::OUTPUT_TABLE), [`flm.output.latex-rendered.pieces`](crate::stdlib::backends::latex_rendered::PIECES_TABLE), [`flm.output.latex-rendered.regions`](crate::stdlib::backends::latex_rendered::REGIONS), [`flm.output.latex-rendered.style`](crate::stdlib::backends::latex_rendered::STYLE_FILE), `flm.output.latex-rendered.document`, `flm.output.latex-rendered.artifacts` | the rendered LaTeX: each tree's LaTeX with its requirements and staged definitions, each piece's LaTeX and words, the regions (`content`, one per piece, `style-package`), the style file, the artifact set, the image copies |
| [`flm.output.latex-recomposed`](crate::stdlib::backends::latex_recomposed::OUTPUT_TABLE), [`flm.latex-recomposed.packages`](crate::stdlib::backends::latex_recomposed::PACKAGES_TABLE), [`flm.latex-recomposed.preamble`](crate::stdlib::backends::latex_recomposed::PREAMBLE_TABLE), `flm.output.latex-recomposed.regions`, `.style`, `.document`, `.artifacts` | each tree's recomposed LaTeX and requirements; the merged package requests; the definition pieces; the regions; the style file; the artifact set; the copies of images |

### Capabilities worth knowing

[`flm.blocks`](crate::stdlib::features::blocks::BLOCKS), refined by
`flm.blocks.structured` (the default) and [`flm.blocks.raw`](crate::stdlib::features::blocks::RAW);
[`flm.userdefs`](crate::stdlib::features::userdefs::USERDEFS), refined by
[`flm.userdefs.expanded`](crate::stdlib::features::userdefs::EXPANDED) (the default) and
[`flm.userdefs.kept`](crate::stdlib::features::userdefs::KEPT), which a kept
definition's `emit-call` rule (the default on `latex-recomposed`) and its
`instantiate-at-lowering` rule require;
[`flm.validated`](crate::stdlib::VALIDATED), the collection of checks, whose members among the standard features
are `flm.blocks.contract-checked`, `flm.refs.check-labels`,
`flm.theorems.check-proofs`, `flm.floats.check-handlers`, `flm.citations.check`,
`flm.input.spliced`, `flm.metadata.read` and `flm.metadata.check-commands`, and to which a math processor adds its check
(`math-passthrough` adds `flm.math.content`);
[`flm.math.rendered`](crate::stdlib::features::math::RENDERED), declared with no
provider, for an extension that renders mathematics.

### Option types of the standard features

Each option type's binding ([`Bind`](crate::model::options::Bind)) says where its value
is set; the value a stage reads is the render value if one is set, otherwise the document
value, otherwise the type's default.

| option type | binding | fields |
|---|---|---|
| [`DocMeta`](crate::stdlib::features::metadata::DocMeta) | document | the metadata as data, read with [`DocMeta::read`](crate::stdlib::features::metadata::DocMeta::read): each key with its value as written, checked against its declared field; `title`, `date` (FLM text), `author` (one or a list, each a name or a map: `name`, `affiliation`, `note` (FLM text), `email` (plain text), other keys), `abstract` (FLM text, blocks), every other key (kept as written; an undeclared one unchecked); the standard features show a key only by a piece of the setting `pieces` or `\metadata{path}`; another feature or an extension shows one by a piece it builds from `flm.metadata.parsed` |
| [`NumberingOptions`](crate::stdlib::features::numbering::NumberingOptions) | either: set on the document, and a render request may set it again, its value then replacing the document's for that render | `counters`: per counter, named in full (`flm.math.equation`), what it is numbered within and its value before it is first advanced ([the numbering guide](crate::guide::numbering)) |
| [`TocOptions`](crate::stdlib::features::toc::TocOptions) | either | `depth` (3): the deepest heading level listed in the table of contents |
| [`TextRenderOptions`](crate::stdlib::backends::text::TextRenderOptions) | render | `width` (80; `None` never wraps), `tab_width` (4), `run_in_stop` (`.`), `link_addresses` (on), `link_addresses_when_shown` (off), `root_heading_level` (1), `table_frame` (`none`; or `box`), `heading_rules` (`ascii`; or `unicode`; also the character of the rule lines around the document's title) |
| [`HtmlRenderOptions`](crate::stdlib::backends::html::HtmlRenderOptions) | render | `title` (`FLM document` where the document states none), `lang`, `source_spans` (off), `run_in_stop`, `definitions` (deliveries a host gives in place of declared content), `required_definitions`, `heading_tags` (a tag per heading kind), `root_heading_level` |
| [`HtmlAllowedUrlSchemes`](crate::stdlib::backends::html::HtmlAllowedUrlSchemes) | render, by Rust code only (not a settings key) | the URL schemes a page's links and images may have: `Listed` (default `http`, `https`, `mailto`, `ftp`, `tel`) or `All` |
| [`LatexRecomposedRenderOptions`](crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions) | render | `unicode` (`Declare` or `Replace`), `unicode_overrides`, `drop_comments`, `skip_packages`, `extra_packages`, `extra_preamble`, `bare_names`, `robust_names`, `style_stem` (`flmrecomposed`; the naming service may prefix it), `style_file` (`WhenNeeded` or `Always`), `heading_hook` (on), `label_hooks` (on), `ref_nohook_command` and `ref_nohook_command_capitalized` (LaTeX text, unset: `\zcref` and `\zcref[S]`), `drop_math_labels_without_refs` (off), `resolved_proof_refs` (off), `image_hook` (on), `float_hook` (on), `float_placement` (`tbph`), `float_preamble` (LaTeX text, `\centering`), `float_starred_past_width` (a physical length, unset), `xnote_hooks` (on), `href_hooks` (on), `code_block_hook` (on), `code_block_nohook_environment` (`verbatim` or `lstlisting`), `cells_hook` (on), `citation_hooks` (on), `citation_pre_space` (LaTeX text, `\unskip~`), `term_hooks` (on), `proof_title_hook` (on); a switch `<construct>_hook` or `_hooks` turns off a construct's LaTeX hooks, a plain name acts in both forms, `<construct>_nohook_<what>` only without the hook ([the switches of the LaTeX hooks](crate::guide::rendering#the-switches-of-the-latex-hooks)) |
| [`LatexRenderedRenderOptions`](crate::stdlib::backends::latex_rendered::LatexRenderedRenderOptions) | render | `style_stem` (`flmx`), `run_in_stop` (`.`), `skip_packages` (`hyperref` there drops its loading line), `extra_packages`, `extra_preamble`; set from the command line as `-O latex-rendered.KEY=VALUE` |
| [`PiecesRenderOptions`](crate::stdlib::backends::pieces::PiecesRenderOptions) | render | `include`, `exclude` (pieces by name; an unknown name is the Warning `flm.pieces.unknown-piece`), `backends` (set by a host from what its compose template places; not a setting) |
| [`RefsRenderOptions`](crate::stdlib::features::refs::RefsRenderOptions) | render | `unresolved`: an unresolved reference is an Error (default) or a Warning |
| [`RefsRecomposeOptions`](crate::stdlib::features::refs::RefsRecomposeOptions) | render | `safe_label_types` (label types written raw, by the text form of their identity), `protect` |
| [`MathRecomposeOptions`](crate::stdlib::features::math::MathRecomposeOptions) | render | `surround_display_math`, `emit_flm_math_environment_macro` |
| [`HeadingsLatexOptions`](crate::stdlib::features::headings::latex::HeadingsLatexOptions) | render | `latex_commands`: the LaTeX sectioning command per heading kind |
| [`AnnotationsRenderOptions`](crate::stdlib::features::annotations::AnnotationsRenderOptions) | render | `hidden` (off): a clean copy without annotations |
| [`GraphicsRenderOptions`](crate::stdlib::features::graphics::GraphicsRenderOptions) | render | `strategy`, `convert` and `magnification` (`raster`, `vector`; 1), each a map by output |

An option value set at the wrong site is refused, not ignored: a render-bound type set on
the document is an [`OptionError`](crate::model::options::OptionError) at
[`Run::new`](crate::core::run::Run::new), and an unknown or misplaced render option value
is [`PlanError::RenderOption`](crate::core::plan::PlanError::RenderOption).

## Recipes

### Render a string to plain text

```rust
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::model::options::OptionValues;
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::stdlib::backends::text::{self, TEXT_OUTPUT, TextRenderOptions};
use flm_core::stdlib::{self, StdlibConfig};

// 1. Registry: a package of the standard features, and a math processor.
//    Build once, reuse for every document.
let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;

// 2. Parse. The caller owns the source and its origin.
let source = Arc::new(
    FlmSource::new("\\section{Title}\n\nSome \\emph{emphasized} text.")
        .with_origin(FlmOrigin::new("doc.flm")),
);
let fragment = parse_fragment(
    registry.lang(),
    source,
    FragmentLayout::default(),
    &ParseOptions::default(),
)?;

// 3. Document: one placed fragment.
let mut content = DocContent::new();
content.place(Arc::new(fragment));
let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));

// 4. Plan: the `text` workflow, wrapping at 40 columns. Holds no document.
let overrides = Overrides {
    render_options: OptionValues::new()
        .with(TextRenderOptions { width: Some(40), ..TextRenderOptions::default() }),
    ..Overrides::none()
};
let plan = Arc::new(Plan::for_workflow(&registry, text::WORKFLOW, &overrides)?);

// 5. Run, and read the printed text out of the table the emit stage wrote.
let mut run = Run::new(doc, plan, Externals::none())?;
run.execute(&RunOptions::new())?;

let output = run.table(TEXT_OUTPUT)?.expect("the `text` workflow writes it");
assert_eq!(output.text, "Title\n=====\n\nSome emphasized text.\n");
assert!(!output.marks.is_empty()); // the position marks of the lowered nodes
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Recompose a document to LaTeX

```rust
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::latex_recomposed::{self, DOCUMENT};
use flm_core::stdlib::{self, StdlibConfig};

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;
let source = Arc::new(
    FlmSource::new("\\section{Title}\\label{sec:t}\n\nSee \\ref{sec:t}: caf\u{e9} \\emph{x}.")
        .with_origin(FlmOrigin::new("doc.flm")),
);
let fragment =
    parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())?;
let mut content = DocContent::new();
content.place(Arc::new(fragment));
let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));

// The `latex-recomposed` workflow: raw tree, safe labels, lowering, emit, final.
let plan = Arc::new(Plan::for_workflow(&registry, latex_recomposed::WORKFLOW, &Overrides::none())?);
let mut run = Run::new(doc, plan, Externals::none())?;
run.execute(&RunOptions::new())?;

// Two artifacts: the recomposed LaTeX (the entry) and the style file it loads.
let set = run.table(DOCUMENT)?.expect("the workflow writes it");
let recomposed = std::str::from_utf8(set.entry().unwrap().as_bytes().unwrap()).unwrap();
assert!(recomposed.ends_with(
    "\\flmHeading[toc=true]\n\\section{Title}{\\flmLabels{\\label{ref1}}}\n\nSee \\flmRef{ref1}: caf\u{e9} \\emph{x}.%%\n"
));
let style = latex_recomposed::style_artifact(&set).unwrap();
let style_text = std::str::from_utf8(style.as_bytes().unwrap()).unwrap();
assert!(style_text.contains("\\RequirePackage{zref-clever}"));
assert!(style_text.contains("\\newunicodechar{\u{e9}}{\\'e}")); // `Declare`, the default mode
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Render a document as LaTeX for LuaLaTeX

```rust
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::latex_rendered::{self, DOCUMENT};
use flm_core::stdlib::{self, StdlibConfig};

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;
let source = Arc::new(
    FlmSource::new("\\section{Title}\\label{sec:t}\n\nSee \\ref{sec:t}: \\emph{x}.")
        .with_origin(FlmOrigin::new("doc.flm")),
);
let fragment =
    parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())?;
let mut content = DocContent::new();
content.place(Arc::new(fragment));
let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));

// The `latex-rendered` workflow: structured tree, numbering, references, lowering, emit,
// regions (the style file), final (a complete `article` document).
let plan = Arc::new(Plan::for_workflow(&registry, latex_rendered::WORKFLOW, &Overrides::none())?);
let mut run = Run::new(doc, plan, Externals::none())?;
run.execute(&RunOptions::new())?;

// Two artifacts: the document (the entry) and the style file it loads.
let set = run.table(DOCUMENT)?.expect("the workflow writes it");
let document = std::str::from_utf8(set.entry().unwrap().as_bytes().unwrap()).unwrap();
assert!(document.starts_with("% flm: latex-rendered; style file flmx."));
assert!(document.contains("\\flmxHeading[kind=section, level=1, toc=true, anchor=sec-t, plain={Title}, alternate={\\flmxSpan[role=flm.heading.title]{Title}}]{\\flmxSpan[role=flm.heading.title]{Title}}"));
assert!(document.contains("\\flmxLink[kind=ref, href={\\#sec-t}, target=sec-t]"));
let style = latex_rendered::style_artifact(&set).unwrap();
let style_text = std::str::from_utf8(style.as_bytes().unwrap()).unwrap();
assert!(style_text.contains("\\RequireLuaTeX"));
assert!(style_text.contains("% flm.latex.def.flmx.headings\n"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Render a document to HTML

```rust
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::backends::html::{self, DOCUMENT, OUTPUT_TABLE};
use flm_core::stdlib::{self, StdlibConfig};

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;
let source = Arc::new(
    FlmSource::new("\\section{Title}\\label{sec:t}\n\nSee \\ref{sec:t}: \\emph{x} & y.")
        .with_origin(FlmOrigin::new("doc.flm")),
);
let fragment =
    parse_fragment(registry.lang(), source, FragmentLayout::default(), &ParseOptions::default())?;
let mut content = DocContent::new();
content.place(Arc::new(fragment));
let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));

// The `html` workflow: structured trees, the anchors, lowering, emit, final.
let plan = Arc::new(Plan::for_workflow(&registry, html::WORKFLOW, &Overrides::none())?);
let mut run = Run::new(doc, plan, Externals::none())?;
run.execute(&RunOptions::new())?;

// One artifact: the page.
let set = run.table(DOCUMENT)?.expect("the workflow writes it");
let page = std::str::from_utf8(set.entry().unwrap().as_bytes().unwrap()).unwrap();
assert!(page.starts_with("<!DOCTYPE html>"));
assert!(page.contains("<title>FLM document</title>"));
// Document text is escaped where it is written.
assert!(page.contains("&amp; y"));

// The content without the page around it, and what each tree needs.
let fragments = run.table(OUTPUT_TABLE)?.expect("the emit stage writes it");
let tree = fragments.trees.values().next().unwrap();
assert!(tree.html().contains("<h1 class=\"flm-pres-block--heading\" id=\"sec-t\" data-flm-heading=\"section\" data-flm-level=\"1\" data-flm-toc=\"true\"><span class=\"flm-pres-span flm-heading-title\">Title</span></h1>"));
let requires: Vec<&str> = tree.requires.iter().map(|name| name.as_str()).collect();
assert_eq!(requires, ["flm.headings.style", "flm.html.style.core", "flm.html.style.headings"]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Spell one character as LaTeX, and learn what its spelling needs

```rust
use flm_core::untechxt::builtin::DEFAULT_TABLE;
use flm_core::untechxt::lookuptable::LookupTable;
use flm_core::untechxt::preamble::{Engine, PreambleNeeds};
use flm_core::untechxt::protection::{ProtectInput, ReplacementProtection, StandardProtection};
use flm_core::untechxt::report::NoReport;
use flm_core::untechxt::{Encoder, default_rules};

// One character: the table's entry holds the LaTeX, a hint saying which mode
// it is valid in and how it ends, and what a document must load to print it.
let one = DEFAULT_TABLE.lookup('\u{1D7D9}').unwrap(); // 𝟙
assert_eq!(one.encoded, r"\mathds{1}");
let mut needs = PreambleNeeds::new();
needs.include(one.needs.unwrap());
let mut preamble = String::new();
needs.write_preamble_for(Engine::PdfLatex, &mut preamble).unwrap();
assert_eq!(preamble, "\\usepackage{dsfont}\n");

// Written into text, the value is wrapped for its mode by the protection
// strategy, as the LaTeX family's escaping does, character by character.
let mut out = String::new();
StandardProtection::text_mode()
    .write_protected(&mut out, &mut NoReport, ProtectInput::new(one.encoded, one.hint))
    .unwrap();
assert_eq!(out, r"\ensuremath{\mathds{1}}");

// A whole string: the encoder writes the LaTeX and reports the same needs for
// everything it wrote, plus the characters no entry spells (kept as they are
// under the default policy).
let encoder = Encoder::new(default_rules());
let (text, report) = encoder.encode_with_report("caf\u{e9} \u{1D7D9} \u{e0a}").unwrap();
assert_eq!(text, "caf\\'e \\ensuremath{\\mathds{1}} \u{e0a}");
assert_eq!(report.needs.chunks().map(|c| c.id()).collect::<Vec<_>>(), ["dsfont"]);
assert_eq!(report.unknown_chars.len(), 1);
```

### Check a document and read its diagnostics

```rust
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::{self, CHECK_WORKFLOW, StdlibConfig};
use flm_core::techy::core::constructs::UnresolvableCommand;
use flm_core::techy::error::DiagnosticInfo;

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;

// `\nope` is declared by no feature; `sec:nowhere` is defined nowhere.
let source = Arc::new(
    FlmSource::new("See \\ref{sec:nowhere} and \\nope.")
        .with_origin(FlmOrigin::new("doc.flm")),
);
let fragment = parse_fragment(
    registry.lang(),
    source,
    FragmentLayout::default(),
    &ParseOptions::default(),
)?;
let mut content = DocContent::new();
content.place(Arc::new(fragment));
let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));

// `check` runs every check the registry holds and produces no output.
let plan = Arc::new(Plan::for_workflow(&registry, CHECK_WORKFLOW, &Overrides::none())?);
let mut run = Run::new(doc, plan, Externals::none())?;
run.execute(&RunOptions::new())?;

// Parse diagnostics and stage diagnostics arrive in one view. Select by
// identifier, never by message text, which is not a stable interface.
let ids: Vec<&str> = run.diagnostics().iter().map(|d| d.identifier()).collect();
assert!(ids.contains(&"flm.refs.unresolved")); // from the resolve stage
assert!(ids.contains(&UnresolvableCommand::IDENTIFIER)); // from the parse
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Read a computed table

```rust
use std::sync::Arc;

use flm_core::core::assembly::make_doc;
use flm_core::model::addr::TreeId;
use flm_core::model::aspects::Label;
use flm_core::model::doc::{DocContent, FragmentLayout};
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, RegistryBuilder, RegistryInputs};
use flm_core::core::run::{Externals, Run, RunOptions};
use flm_core::lang::{FlmOrigin, FlmSource, ParseOptions, parse_fragment};
use flm_core::model::options::OptionValues;
use flm_core::stdlib::features::refs::LABELS;
use flm_core::stdlib::{self, CHECK_WORKFLOW, StdlibConfig};

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;

let source = Arc::new(
    FlmSource::new("\\section{Introduction}\\label{sec:intro}\n\nText.")
        .with_origin(FlmOrigin::new("doc.flm")),
);
let fragment = parse_fragment(
    registry.lang(),
    source,
    FragmentLayout::default(),
    &ParseOptions::default(),
)?;
let mut content = DocContent::new();
let tree = content.place(Arc::new(fragment));
let doc = Arc::new(make_doc(content, OptionValues::new(), &registry));
assert_eq!(tree, TreeId::tree(0));

let plan = Arc::new(Plan::for_workflow(&registry, CHECK_WORKFLOW, &Overrides::none())?);
let mut run = Run::new(doc, plan, Externals::none())?;
run.execute(&RunOptions::new())?;

// A caller may read any table of the registry. `Ok(None)` would mean that no
// scheduled stage writes it; a declared write always installs, if only empty.
let labels = run.table(LABELS)?.expect("the label scan is scheduled");
let point = labels
    .by_label
    .get(&Label::parse("sec:intro").expect("a well-formed label").into())
    .expect("the heading carries it");
assert_eq!(point.addr.tree, tree);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Describe the environment

From the command line: `flm info` prints pages; `--json` gives data. The pages describe
what a document may write and set, never its content.

```text
$ flm info --json -d paper.flm features/            # the features of paper.flm's environment
$ flm info --json -d paper.flm '\cite'              # how \cite is written, its arguments and roles
$ flm info --json settings/text                     # each key: type, default, in_effect {value, origin}
$ flm info --json -p latex-rendered workflows/latex-rendered   # the plan: stages in order
```

From Rust, with the crates `flm-core`, `flm-info` and `serde_json` (the crate
documentation of `flm_info` holds these lines in its tested example):

```rust,ignore
use std::sync::Arc;
use flm_core::core::plan::{Overrides, Plan};
use flm_core::core::registry::{PackageEntry, PackageFactory, RegistryBuilder, RegistryInputs};
use flm_core::core::settings::PackageSettings;
use flm_core::lang::mint::CallableKind;
use flm_core::stdlib::{self, StdlibConfig};
use flm_info::Environment;

let mut builder = RegistryBuilder::new();
builder.use_package(stdlib::add_features(PackageEntry::new("std"), StdlibConfig::new()));
builder.use_package(flm_core::math_passthrough::package());
let registry = builder.build(&RegistryInputs::new())?;
let plan = Plan::for_workflow(&registry, "text", &Overrides::none())?;
let std = PackageFactory::new("std", |settings: &PackageSettings| {
    Ok(stdlib::add_features_from_settings(PackageEntry::new("std"), settings))
})?;
let factories = vec![std, flm_core::math_passthrough::factory()?];
let env = Environment::new(registry, Some(Arc::new(plan)), factories);

let section = env.command(CallableKind::Macro, "section");   // Vec<CommandView>
let json = serde_json::to_value(&section)?;                  // every view serializes
let pages = flm_info::pages::Tree::new(&env, None);          // the pages of `flm info`
```

With the cargo feature `flm-host` of `flm-info`, `Environment::of_prepared(&prepared)`
describes a document prepared by `flm_host::session::prepare`, with the settings in
effect and where each was written.

### Read diagnostics as JSON

From the command line, `--json-messages` turns standard error into JSON lines; standard
output and the exit status are unchanged:

```text
$ flm check --json-messages paper.flm 2> problems.jsonl; echo $?
1
$ head -2 problems.jsonl
{"kind":"messages","flm":"0.9.0","format":1}
{"kind":"diagnostic","severity":"error","id":"core.specs.unresolvable-command","data":{"name":"nosuchmacro","escape_char":"\\","detail":null},"message":"cannot resolve command ‘\\nosuchmacro’","place":{"file":"paper.flm","offset":47,"line":4,"column":27,"end":{"offset":59,"line":4,"column":39}},"frames":[…]}
```

Match on `kind` and `id` (with `data`), never on `message`. From Rust, the host library
makes the same records: `flm_host::report::Record::of_diagnostic(&diagnostic, &offsets)`
for a diagnostic of `flm_host::session::build`, whose `Built::content_offsets` gives the
offsets; each record serializes with `serde_json::to_string`, and `Record::meta()` is the
header.

## Pitfalls for code that uses the library

1. **The recursion guard trusts the declared stack.** Guarded work must run on a
   worker thread, one that declared its stack size; the library's own have
   [`WORKER_STACK_SIZE`](crate::lang::guard::WORKER_STACK_SIZE) bytes of stack. The
   entry points arrange that themselves. A recursive walk of a tree
   of your own is guarded only if you build it with
   [`guard::walker`](crate::lang::guard::walker) (or `restager`, `recomposer`); run it
   inside [`on_worker_thread`](crate::lang::guard::on_worker_thread) so that it has the
   budget of a declared stack. Declaring, with
   [`mark_worker_thread`](crate::lang::guard::mark_worker_thread), a size above the
   thread's real stack brings back the stack overflow the requirement prevents. Where the
   operating system refuses a thread, a parse reports
   [`WorkerThreadUnavailable`](crate::lang::parse::WorkerThreadUnavailable) rather than
   running under the small budget of a thread that is not marked.
2. **An option value set at the wrong site is refused, not ignored.** Each option type
   carries a [`Bind`](crate::model::options::Bind):
   [`Document`](crate::model::options::Bind::Document) (set with
   [`make_doc`](crate::core::assembly::make_doc)),
   [`Render`](crate::model::options::Bind::Render) (set in
   [`PlanRequest::render_options`](crate::core::plan::PlanRequest#structfield.render_options)
   or [`Overrides`](crate::core::plan::Overrides)),
   [`Either`](crate::model::options::Bind::Either), or
   [`Registry`](crate::model::options::Bind::Registry) (the feature holds the value; no
   stage may read one, and a plan whose stage does is refused with
   [`PlanError::RegistryBoundRead`](crate::core::plan::PlanError::RegistryBoundRead)).
   [`TextRenderOptions`](crate::stdlib::backends::text::TextRenderOptions) set on the
   document is an [`OptionError`](crate::model::options::OptionError) at
   [`Run::new`](crate::core::run::Run::new).
3. **A rule selection means nothing outside its own registry.** The rule indices in
   [`SelectedRules`](crate::core::plan::SelectedRules) belong to the registry the plan was
   built against; so does the whole plan. [`PlanKey`](crate::core::plan::PlanKey) covers
   the registry's identity, so it is a safe cache key. In a plan request, refer to rules
   by name ([`LoweringSelection`](crate::core::registry::LoweringSelection)).
4. **A stage reads and writes only what it declared.** An undeclared
   [`StageCx::get`](crate::core::run::StageCx::get) or
   [`StageOut::table`](crate::core::data::store::StageOut::table) is an
   [`AccessError`](crate::core::data::store::AccessError) identifying the stage and the
   table, never a silent `None`. Declare reads in [`Needs`](crate::core::stage::Needs) and
   writes in [`StageDecl`](crate::core::stage::StageDecl). A caller reading through
   [`Run::table`](crate::core::run::Run::table) is not restricted.
5. **The error gate stops only before `Io` stages, and the standard features
   register none.** A run that recorded an Error stops before the first batch holding an
   [`Effect::Io`](crate::core::stage::Effect::Io) stage, unless
   [`RunOptions::continue_with_errors`](crate::core::run::RunOptions#structfield.continue_with_errors)
   is set. The backends write their output into tables, so
   [`Plan::first_io_batch`](crate::core::plan::Plan::first_io_batch) is `None` for a plan
   built from the standard features alone: a document full of errors still renders. Check
   [`DiagnosticsView::has_errors`](crate::core::run::DiagnosticsView::has_errors) where
   errors should stop something.
6. **Placing one fragment twice makes two trees**: two
   [`TreeId`](crate::model::addr::TreeId)s, two sets of computed data. The fragment's
   parse diagnostics are reported once, at the first place the walk reaches it. The
   trees that assembly stages add take identifiers after the author's trees, but a tree
   added before the author's trees comes first in the walk: the first tree of the walk
   is not always an author's tree (with the standard features, it is the tree of the table
   of contents).
7. **Iterating a map keyed by [`NodeAddr`](crate::model::addr::NodeAddr) is not document
   order** (trees in identifier order, nodes in storage order). Document order is
   [`DocContent::walk`](crate::model::doc::DocContent::walk), or in a stage
   [`StageCx::walk`](crate::core::run::StageCx::walk); reading
   [`StageCx::trees`](crate::core::run::StageCx::trees) one after the other is not,
   because a placed tree's nodes come in the middle of the tree that places it: sort by
   [`StageCx::position`](crate::core::run::StageCx::position).
8. **A synthesized value's node identifiers mean something only inside the stage call
   that built it.** Never key a table installed into the run's store by an address inside
   a value; the store refuses a table piece classified as a fact about the document when
   it comes from a [value catch-up](crate::guide::concepts_overview#value-catch-up)
   ([`StoreError::DocumentFactInValue`](crate::core::data::store::StoreError::DocumentFactInValue)).
   A catch-up shadows a recomputed table **whole**: a stage run again over a value sees
   none of the document's entries in that table.
9. **Diagnostic messages are not an interface.** Match
   [`Diagnostic::identifier`](crate::techy::error::Diagnostic::identifier) and the
   condition's data. [`crate::dump::diag`] selects by identifier and narrows by covered
   text, position, severity and data.
10. **Depend on techy through [`crate::techy`]**, never on a `techy` crate of your own:
    two versions in one build are two unrelated sets of types.

## Not implemented today

Say so plainly rather than describing any of this as if it existed:

- **Output formats**: the library ships four backends,
  [`text`](crate::stdlib::backends::text),
  [`latex-recomposed`](crate::stdlib::backends::latex_recomposed),
  [`latex-rendered`](crate::stdlib::backends::latex_rendered) and
  [`html`](crate::stdlib::backends::html). The HTML backend writes one page; a
  multi-file HTML output (a second final stage of the same backend) is not implemented.
  The recomposed LaTeX of the theorem environments does not write a counter hierarchy
  (theorems numbered within sections) into the declarations: LaTeX numbers the theorem
  kinds in one sequence regardless of the document's numbering options.
- **Mathematics** is carried through as source text by the library's math processor
  `math-passthrough`; it does not parse it, except the argument of a text command, which
  is document content ([`math::text`](crate::stdlib::features::math::text)). No renderer
  of mathematics is part of the library ([`flm.math.rendered`](crate::stdlib::features::math::RENDERED)
  has no provider in it); the HTML page loads a formula renderer from an address. The
  JavaScript extension `math-mathjax` (in the repository, not in the library) checks the
  commands against MathJax's packages and can write MathML
  ([mathematics processed by MathJax](crate::guide::command_line#mathematics-processed-by-mathjax)).
- **Markup**: no numbering of anything but headings, equation lines, list items, xnotes,
  theorems, floats and cited works; no links but to a labeled reference point of the same
  document, to a label of another document that the caller installs in the external
  table [`flm.refs.external-index`](crate::stdlib::features::refs::EXTERNAL_INDEX), and
  to an address outside the document; no configuration block inside a document's body;
  no command definition in a document's body (no `\newcommand`); no `\tableofcontents`
  command (the output places the table of contents as a piece). The heading key
  `pdfbookmark` is reserved and reported as not implemented. An indent of a given
  amount in a lines section (`\indent[1.5em]`) is not available.
- **Configuration files**: `flm-core` reads no file and no front matter; parsing settings,
  typographic substitutions and user definitions are fixed when the registry is built.
  Settings written as data are read through each feature's
  [`SettingsDecl`](crate::core::settings::SettingsDecl), and a
  [`PackageCatalog`](crate::core::registry::PackageCatalog) looks packages up by name;
  `flm-core` ships no [`PackageResolver`](crate::core::registry::PackageResolver) and no
  [`ArtifactNamer`](crate::core::artifact::ArtifactNamer). The host library `flm-host`
  provides the namer, reads front matter, and writes the outputs; the crate `flm-ext`
  provides the resolver of extensions, which the host library uses.

## Where to look next

| to | load |
|---|---|
| work with the tree, elements, aspects, addresses, tables, synthesized values | [AI guide: document model](crate::guide::ai_guide_document_model) |
| understand stages, capabilities, plans, the runner, value catch-up | [AI guide: pipeline](crate::guide::ai_guide_pipeline) |
| write features, elements, stages, lowering rules, backends | [AI guide: extending FLM](crate::guide::ai_guide_extending) |
| write an extension, as data, in JavaScript, or in Rust compiled to WebAssembly or into the program | [Extensions](crate::guide::extending#extensions) |
| find where extensions are looked for | [Where extensions are looked for](crate::guide::command_line#where-extensions-are-looked-for) |
| embed the library: entry points, options, services, WebAssembly | [AI guide: embedding](crate::guide::ai_guide_embedding) |

The guide pages for people, by module path: [`crate::guide::introduction`],
[`crate::guide::language_syntax`] (the author's full reference),
[`crate::guide::std_flm`] (the baseline of the language, "std flm"),
[`crate::guide::command_line`] (the `flm` program), [`crate::guide::concepts_overview`]
(every concept, one section each), [`crate::guide::document_model`],
[`crate::guide::pipeline`], [`crate::guide::rendering`], [`crate::guide::numbering`],
[`crate::guide::extending`], [`crate::guide::embedding`], [`crate::guide::panics`],
[`crate::guide::python_flm_migration`].
