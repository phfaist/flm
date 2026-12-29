//! This module provides [`parse_fragment`] and [`parse_fragment_with_state`],
//! which parse FLM source text into a [`Fragment`], along with their options
//! ([`ParseOptions`]) and the errors that they return ([`FragmentError`]).
//!
//! A parse uses a [built language](BuiltLang): the language that
//! [`crate::lang::build`] creates from the definitions declared in the
//! registry. You usually obtain the built language with
//! [`FlmRegistry::lang`](crate::core::registry::FlmRegistry::lang). The
//! returned [`Fragment`] contains the source, the parsed tree, and the
//! [diagnostics](crate::guide::concepts_overview#diagnostics) reported during
//! the parse. To parse a document made of several files, use
//! [`crate::model::assemble`].
//!
//! A parse is *tolerant*: the parser reports each problem in the source as a
//! diagnostic and continues. The tree therefore always covers the whole
//! source. A parse returns an error and no fragment only in the three cases
//! of [`FragmentError`]: the content is nested too deeply, a fault in the
//! program aborts the parse, or the operating system fails to create a thread
//! for the parse. An error in the syntax of the document never causes a
//! `FragmentError`.
//!
//! A parse starts from a *parsing state*, which contains the scope stack of
//! the packages that resolve the commands, the rules of the tokenizer, and the
//! parsing mode. [`parse_fragment`] starts from the initial state of the built
//! language ([`BuiltLang::initial_state`]). [`parse_fragment_with_state`]
//! starts from a state that the caller derives from the initial state with
//! [`BuiltLang::derive_state`], for instance to add a [scoped
//! package](BuiltLang::scoped_package).
//!
//! The source is passed as an `Arc<FlmSource>`. Besides the text, an
//! [`FlmSource`] contains the [origin](crate::lang::FlmOrigin) of the text,
//! usually the path of the file. Diagnostics use the origin to name the file,
//! and the parser of `\input` uses it to detect a file that includes itself.
//!
//! A parse runs on a [worker
//! thread](crate::lang::guard#the-worker-thread-requirement): a thread whose
//! stack was declared with
//! [`mark_worker_thread`](crate::lang::guard::mark_worker_thread). If the
//! calling thread is not a worker thread, the parse functions run the parse on
//! a new worker thread. The caller therefore does not need to create one.

use std::fmt;
use std::sync::Arc;

use techy::core::constructs::{ConstructParser, DescentLimitExceeded};
use techy::core::node::BuildId;
use techy::core::{Language, ParsingState};
use techy::error::{Diagnostic, DiagnosticInfo, ParseError};
use techy::source::SourceSpan;

use crate::model::doc::{Fragment, FragmentLayout};
use crate::lang::build::BuiltLang;
use crate::lang::flm::Flm;
use crate::lang::guard::{self, NestingTooDeep};
use crate::lang::input::{InputResolver, Placements};
use crate::lang::origin::{FlmDiagnostic, FlmOrigin, FlmSource};

/// A `ParseOptions` value contains the settings of one parse that replace the
/// settings of the built language.
///
/// A field that is `None` keeps the setting of the built language.
/// `ParseOptions::default()` therefore keeps every setting of the built
/// language.
#[derive(Clone, Default)]
pub struct ParseOptions {
    /// The maximum number of diagnostics that this parse stores. `None` keeps
    /// the cap of the built language
    /// ([`LangInputs::diagnostics_limit`](crate::lang::LangInputs::diagnostics_limit)).
    /// Diagnostics beyond the cap are not stored, but they are counted.
    pub max_diagnostics: Option<usize>,
    /// The input resolver of this parse: the object that finds and reads the
    /// file that an `\input` command refers to ([`InputResolver`]). `None`
    /// keeps the input resolver of the built language.
    ///
    /// For instance, a program that records the files read during a build can
    /// set an input resolver that records each file that it reads.
    pub input_resolver: Option<Arc<dyn InputResolver>>,
    /// The standard state of this parse: the parsing state that the events
    /// [`FlmEvent::StandardScope`](crate::lang::FlmEvent::StandardScope) and
    /// [`FlmEvent::StandardState`](crate::lang::FlmEvent::StandardState)
    /// restore in an argument or a body whose declaration carries them. `None`
    /// keeps the initial state of the built language
    /// ([`BuiltLang::initial_state`]).
    ///
    /// The state must be derived from the initial state of the built language
    /// with [`BuiltLang::derive_state`]. Set it when you parse from a state of
    /// your own ([`parse_fragment_with_state`]) and the content read in the
    /// standard state must keep a [scoped package](BuiltLang::scoped_package)
    /// that you added to that state. For instance, when the library parses the
    /// template of a [user
    /// definition](crate::lang::rewrites::userdefs::Definition), it sets the
    /// standard state to the parsing state of templates in text mode, which
    /// contains the package of the placeholders. The placeholders therefore
    /// remain available in content read in the standard state.
    ///
    /// The event
    /// [`FlmEvent::ExitMathContext`](crate::lang::FlmEvent::ExitMathContext),
    /// which the argument of `\text` carries, restores the mode and the
    /// tokenizer rules of the standard state where no text encloses the
    /// mathematics: in a parse from a state in math mode.
    pub standard_state: Option<Arc<ParsingState<Flm>>>,
}

impl fmt::Debug for ParseOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseOptions")
            .field("max_diagnostics", &self.max_diagnostics)
            .field("input_resolver", &self.input_resolver.as_ref().map(|_| "…"))
            .field("standard_state", &self.standard_state.as_ref().map(|_| "…"))
            .finish()
    }
}

/// Two `ParseOptions` values are equal if they have the same cap on
/// diagnostics, the same input resolver and the same standard state. Two input
/// resolvers, or two standard states, are the same if both are `None`, or if
/// both point to the same allocation.
impl PartialEq for ParseOptions {
    fn eq(&self, other: &ParseOptions) -> bool {
        self.max_diagnostics == other.max_diagnostics
            && match (&self.input_resolver, &other.input_resolver) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
            && match (&self.standard_state, &other.standard_state) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
}

impl Eq for ParseOptions {}

/// The error that a parse returns when it cannot produce a tree.
///
/// A parse reports each problem in the source as a diagnostic and continues.
/// An error in the syntax of the document therefore never causes a
/// `FragmentError`. [`FragmentError::diagnostic`] returns a diagnostic that
/// reports the error, to be recorded in place of the missing tree.
#[derive(Debug)]
pub enum FragmentError {
    /// The content is nested too deeply, and the recursion guard stopped the
    /// parse. The diagnostic has the condition [`NestingTooDeep`] and the
    /// position at which the guard stopped the parse.
    NestingTooDeep(FlmDiagnostic),
    /// A fault in the program aborted the parse. Either a construct parser
    /// violated a requirement of techy's parser, or code that the language or
    /// an extension supplies to techy failed, for instance the code that builds
    /// the extension data of a node. The [`ParseError`] is the error with which
    /// techy aborted the parse.
    Aborted(ParseError<FlmOrigin>),
    /// The parse did not run: the calling thread is not a worker thread, and
    /// the operating system failed to create one. The diagnostic has the
    /// condition [`WorkerThreadUnavailable`] and the position of the start of
    /// the source.
    WorkerThread(FlmDiagnostic),
}

impl FragmentError {
    /// Returns the diagnostic, at error severity, that reports this error. A
    /// program records this diagnostic for a fragment that could not be parsed.
    ///
    /// For [`NestingTooDeep`](FragmentError::NestingTooDeep) and
    /// [`WorkerThread`](FragmentError::WorkerThread), returns the diagnostic of
    /// the variant. For [`Aborted`](FragmentError::Aborted), returns a
    /// diagnostic with the condition [`AbortCondition`], at the span of the
    /// [`ParseError`]. This condition contains the identifier and the message
    /// of the `ParseError`.
    pub fn diagnostic(&self) -> FlmDiagnostic {
        match self {
            FragmentError::NestingTooDeep(diagnostic) => diagnostic.clone(),
            FragmentError::Aborted(error) => abort_diagnostic(error),
            FragmentError::WorkerThread(diagnostic) => diagnostic.clone(),
        }
    }
}

impl fmt::Display for FragmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FragmentError::NestingTooDeep(diagnostic) => write!(f, "{}", diagnostic.message()),
            FragmentError::Aborted(error) => write!(f, "{}", abort_diagnostic(error).message()),
            FragmentError::WorkerThread(diagnostic) => write!(f, "{}", diagnostic.message()),
        }
    }
}

impl std::error::Error for FragmentError {}

/// Returns the diagnostic, at error severity, that reports the abort `error`:
/// a diagnostic with the condition [`AbortCondition`], at the span of `error`.
fn abort_diagnostic(error: &ParseError<FlmOrigin>) -> FlmDiagnostic {
    let condition =
        AbortCondition { identifier: error.identifier().to_string(), message: error.message() };
    Diagnostic::error(condition, error.span().clone())
}

/// The error that is reported when a fault in the program or in an extension
/// aborts a parse (id `flm.lang.parse-aborted`).
///
/// A document cannot cause this error. techy aborts the parse with a
/// [`ParseError`], and the parse function returns [`FragmentError::Aborted`]
/// and no fragment. Reported by [`FragmentError::diagnostic`], at the span of
/// the `ParseError`.
///
/// The condition contains the identifier and the message of the `ParseError`.
/// The `ParseError` itself is available in [`FragmentError::Aborted`].
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.lang.parse-aborted",
    message = "{message} (parse error ‘{identifier}’)"
)]
pub struct AbortCondition {
    /// The identifier of the condition of the [`ParseError`].
    pub identifier: String,
    /// The message of the [`ParseError`].
    pub message: String,
}

/// The error that is reported when the operating system fails to create a
/// worker thread for a parse or a rewrite pass (id
/// `flm.lang.worker-thread-unavailable`).
///
/// The parse functions of this module, the expand pass
/// ([`expand`](crate::lang::rewrites::userdefs::expand)) and the splicing pass
/// ([`splice`](crate::lang::rewrites::input::splice)) run on a [worker
/// thread](crate::lang::guard#the-worker-thread-requirement). When the calling
/// thread is not a worker thread, these functions create one. If the operating
/// system fails to create it, the parse or the pass does not run, and the
/// function reports this error: a parse function returns
/// [`FragmentError::WorkerThread`] and no fragment, and a pass returns no tree.
///
/// The parse or the pass does not run on the calling thread instead. On a
/// thread that is not a worker thread, the recursion guard has a small default
/// budget and refuses content that is only moderately nested.
#[derive(Debug, Clone, PartialEq, Eq, DiagnosticInfo)]
#[diagnostic(
    id = "flm.lang.worker-thread-unavailable",
    message = "Failed to create a thread with a sufficiently large stack: {detail}"
)]
pub struct WorkerThreadUnavailable {
    /// The operating system's error message.
    pub detail: String,
}

/// A `LanguageFor` is the techy [`Language`] that one parse uses. It borrows
/// the language of the [`BuiltLang`] if the options of the parse change none
/// of its settings, and owns a language built with these options otherwise.
enum LanguageFor<'a> {
    Shared(&'a Language<Flm>),
    Owned(Language<Flm>),
}

impl LanguageFor<'_> {
    fn get(&self) -> &Language<Flm> {
        match self {
            LanguageFor::Shared(language) => language,
            LanguageFor::Owned(language) => language,
        }
    }
}

/// Returns the language for a parse with `lang` and `options`. A cap on
/// diagnostics equal to the cap of `lang` does not count as a change.
fn language_for<'a>(lang: &'a BuiltLang, options: &ParseOptions) -> LanguageFor<'a> {
    let limit = match options.max_diagnostics {
        Some(limit) if Some(limit) != lang.driver().diagnostics_limit_setting() => Some(limit),
        _ => None,
    };
    match (limit, &options.input_resolver, &options.standard_state) {
        (None, None, None) => LanguageFor::Shared(lang.language()),
        (limit, resolver, standard) => LanguageFor::Owned(lang.language_recording(
            limit.or(lang.driver().diagnostics_limit_setting()),
            resolver.clone(),
            standard.clone(),
            None,
        )),
    }
}

/// Parses `source` with the built language `lang`, starting from the initial
/// parsing state of `lang` ([`BuiltLang::initial_state`]), and returns the
/// resulting fragment.
///
/// The parse is tolerant: each problem in the source is reported as a
/// diagnostic of the returned fragment ([`Fragment::diags`]). The parse runs on
/// a worker thread; see the [module documentation](crate::lang::parse).
///
/// `layout` specifies how the block-structure pass lays out the top level of
/// the fragment: as blocks, as inline content, or as blocks only if the top
/// level contains a block ([`FragmentLayout`]). The parse stores `layout` in
/// the fragment and does not use it otherwise. `options` replaces settings of
/// `lang` for this parse, such as the maximum number of stored diagnostics
/// ([`ParseOptions`]).
///
/// To parse from another parsing state, use [`parse_fragment_with_state`]. To
/// parse a document made of several files, use [`crate::model::assemble`].
///
/// # Errors
///
/// Returns an error, and no fragment, in the following cases:
///
/// - [`FragmentError::NestingTooDeep`] if the content is nested more deeply
///   than the recursion guard allows;
/// - [`FragmentError::Aborted`] if a fault in the program aborts the parse;
/// - [`FragmentError::WorkerThread`] if the operating system fails to create a
///   worker thread.
///
/// [`FragmentError::diagnostic`] returns the diagnostic to record in place of
/// the fragment.
///
/// # Examples
///
/// ```
/// use std::sync::Arc;
/// use flm_core::model::doc::FragmentLayout;
/// use flm_core::lang::{
///     build_language, parse_fragment, FlmOrigin, FlmSource, LangInputs, ParseOptions,
/// };
///
/// // A language without any feature: it contains only FLM's structural
/// // elements.
/// let lang = build_language(LangInputs::new());
/// let source = Arc::new(FlmSource::new("one {two} \\emph{three}")
///     .with_origin(FlmOrigin::new("note.flm")));
///
/// let fragment = parse_fragment(
///     &lang, source, FragmentLayout::default(), &ParseOptions::default(),
/// ).expect("the input is shallow enough to parse");
///
/// // The tree covers the whole input, ...
/// assert!(fragment.tree().root().child_count() > 0);
/// // ... and `\emph`, which is not defined in any feature of this language, is
/// // reported as a diagnostic.
/// let unresolved = fragment.diags().with_identifier("core.specs.unresolvable-command");
/// assert_eq!(unresolved.count(), 1);
/// ```
pub fn parse_fragment(
    lang: &BuiltLang,
    source: Arc<FlmSource>,
    layout: FragmentLayout,
    options: &ParseOptions,
) -> Result<Fragment, FragmentError> {
    parse_fragment_with_state(lang, source, layout, options, Arc::clone(lang.initial_state()))
}

/// Same as [`parse_fragment`], but starts the parse from the parsing state
/// `state`.
///
/// `state` must be derived from the initial parsing state of `lang` with
/// [`BuiltLang::derive_state`]. A state derived in this way contains the
/// packages of the features and the structural elements of the language. For
/// instance, you can add a [scoped package](BuiltLang::scoped_package) to the
/// state, or replace its scope stack with a stack of your own that starts with
/// [`BuiltLang::base_scope`]. The library parses the template of a [user
/// definition](crate::lang::rewrites::userdefs::Definition) from such a state,
/// which contains the package of the placeholders.
///
/// The standard state of the parse, which the event
/// [`FlmEvent::StandardState`](crate::lang::FlmEvent::StandardState) restores
/// in some arguments and bodies, remains the initial state of `lang`. To use
/// another standard state, such as `state` itself, set
/// [`ParseOptions::standard_state`].
///
/// To parse a whole document from a parsing state of your own, use
/// [`assemble_with_state`](crate::model::assemble::assemble_with_state).
///
/// # Errors
///
/// Returns the same errors as [`parse_fragment`].
pub fn parse_fragment_with_state(
    lang: &BuiltLang,
    source: Arc<FlmSource>,
    layout: FragmentLayout,
    options: &ParseOptions,
    state: Arc<ParsingState<Flm>>,
) -> Result<Fragment, FragmentError> {
    parse_fragment_with_root(lang, source, layout, options, state, None)
}

/// A parser of the top level of a source, which a parse runs instead of the root parser of
/// the language.
pub(crate) type RootParser<'p> = dyn ConstructParser<Flm, Output = BuildId> + Send + 'p;

/// Same as [`parse_fragment_with_state`], but parses the top level of `source` with `root`
/// where it is given.
///
/// # Errors
///
/// Returns the same errors as [`parse_fragment`].
pub(crate) fn parse_fragment_with_root(
    lang: &BuiltLang,
    source: Arc<FlmSource>,
    layout: FragmentLayout,
    options: &ParseOptions,
    state: Arc<ParsingState<Flm>>,
    root: Option<&mut RootParser<'_>>,
) -> Result<Fragment, FragmentError> {
    parse_with(language_for(lang, options).get(), source, layout, state, root)
}

/// Returns the language with which [`crate::model::assemble`] parses each file
/// of a document: the language of `lang` with the options `options`, and with
/// a driver that records the heading inputs in `placements`.
pub(crate) fn language_for_assembly(
    lang: &BuiltLang,
    options: &ParseOptions,
    placements: Arc<Placements>,
) -> Language<Flm> {
    let limit = options.max_diagnostics.or(lang.driver().diagnostics_limit_setting());
    lang.language_recording(
        limit,
        options.input_resolver.clone(),
        options.standard_state.clone(),
        Some(placements),
    )
}

/// Parses `source` with `language`, starting from the parsing state `state`,
/// and returns the resulting fragment. If `root` is given, it is the parser of
/// the top level of the source; otherwise, the root parser of `language` is
/// used. Like [`parse_fragment`], this function runs the parse on a worker
/// thread.
///
/// # Errors
///
/// Returns the same errors as [`parse_fragment`].
pub(crate) fn parse_with(
    language: &Language<Flm>,
    source: Arc<FlmSource>,
    layout: FragmentLayout,
    state: Arc<ParsingState<Flm>>,
    root: Option<&mut RootParser<'_>>,
) -> Result<Fragment, FragmentError> {
    let run = || parse_in(language, Arc::clone(&source), layout, state, root);
    match guard::on_worker_thread(run) {
        Ok(result) => result,
        Err(error) => Err(FragmentError::WorkerThread(Diagnostic::error(
            WorkerThreadUnavailable::new(error.to_string()),
            SourceSpan::new(&source, 0..0),
        ))),
    }
}

/// Performs the parse of [`parse_with`].
/// The calling thread must be a worker thread; see [`crate::lang::guard`].
fn parse_in(
    language: &Language<Flm>,
    source: Arc<FlmSource>,
    layout: FragmentLayout,
    state: Arc<ParsingState<Flm>>,
    root: Option<&mut RootParser<'_>>,
) -> Result<Fragment, FragmentError> {
    let setup = language.parse_setup(Arc::clone(&source)).with_initial_state(state);
    let result = match root {
        Some(root) => setup.with_root_parser(root).parse(),
        None => setup.parse(),
    };
    match result {
        Ok(result) => Ok(Fragment::new(source, Arc::new(result.tree), result.diagnostics, layout)),
        Err(error) => match error.data().downcast_ref::<DescentLimitExceeded>() {
            Some(refusal) => Err(FragmentError::NestingTooDeep(Diagnostic::error(
                NestingTooDeep::new(refusal.detail.clone()),
                error.span().clone(),
            ))),
            None => Err(FragmentError::Aborted(error)),
        },
    }
}
