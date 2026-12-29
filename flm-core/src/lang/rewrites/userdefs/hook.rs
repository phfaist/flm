//! This module defines the [`Expand`] aspect, which rewrites the use sites of
//! an element during the [expand pass](super::expand), along with the
//! interfaces that an implementation of this aspect works with: [`Expander`]
//! and [`PlaceholderBindings`].
//!
//! An [aspect](crate::guide::concepts_overview#elements-and-aspects) is a piece
//! of behavior attached to an element. An implementation of the [`Expand`]
//! aspect is called an *expansion hook*. The expand pass visits the nodes of a
//! tree from the root down. At each node whose element carries an expansion
//! hook (a *use site*), the pass calls [`Expand::expand`], provided that the
//! [expansion policy](ExpandPolicy) of the hook is in the [`ExpandSet`] of this
//! run of the pass. The hook returns the nodes that replace the use site
//! ([`Expansion::Emit`]), or leaves the use site unchanged
//! ([`Expansion::Default`]).
//!
//! An expansion hook usually instantiates a compiled template at the use site
//! with [`Expander::instantiate`]. The [placeholder
//! bindings](PlaceholderBindings) that the hook passes to this method return
//! the value of each placeholder of the template at this use site. A hook
//! reports a problem at the use site with [`Expander::recover`], which replaces
//! the use site by its literal source text.
//!
//! The standard expansion hook is [`UserDefinition`](super::UserDefinition),
//! the data of the element of a user definition. It instantiates the template
//! of the definition with [`DefinitionBindings`](super::DefinitionBindings),
//! which give each placeholder the content of the corresponding argument or of
//! the body at the use site. A feature can attach an expansion hook of its own
//! to the element of a definition, for instance to compute the values of the
//! extra placeholders of the template
//! ([`Definition::extra_placeholder`](super::Definition::extra_placeholder)).
//! Such a hook lays the values that it computes over `DefinitionBindings` with
//! [`ExtraValues::over`](super::ExtraValues::over), or implements
//! [`PlaceholderBindings`] itself. The guide describes this case in [templates
//! with values the feature
//! computes](crate::guide::extending#templates-with-values-the-feature-computes).

use std::fmt;
use std::sync::Arc;

use techy::core::node::{BuildId, NodeBuildError, NodeRef, NodeSlice, NodeTree};
use techy::transform::{RestageContext, RestageError};

use crate::lang::copy::CopyError;
use crate::lang::flm::Flm;
use crate::lang::BuiltLang;
use crate::lang::mint::{ArgumentValueError, ArgumentValueReader};
use crate::lang::origin::{FlmDiagnostic, FlmSpan};
use crate::lang::rewrites::userdefs::definition::{ArgumentValues, ModeVariant};
use crate::lang::rewrites::userdefs::template::{CompiledTemplate, PlaceholderTarget};
use crate::lang::rewrites::userdefs::values::TemplateValue;

/// The context through which an expansion hook builds the nodes that replace a
/// use site.
///
/// `ExpandCx` is techy's [`RestageContext`] for FLM trees. Its two type
/// parameters `()` are the annotation types of the input tree and of the
/// expanded tree: FLM trees carry no annotations.
pub type ExpandCx<'t> = RestageContext<'t, Flm, (), ()>;

/// An `ExpandPolicy` is the expansion policy of a user definition, which
/// specifies the plans in which the use sites of the definition are expanded.
///
/// In settings, you give the expansion policy of a definition in its key
/// `expand`, as `always` or `per-plan`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Deserialize)]
#[derive(schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ExpandPolicy {
    /// The use sites are expanded in every plan. The rewrite stage
    /// `flm.userdefs.expand-always` expands those that a document holds. Where a
    /// plan expands the use sites of a `per-plan` definition, the rewrite stage
    /// `flm.userdefs.expand` expands with them the `always` use sites that the
    /// template of that definition holds.
    Always,
    /// The use sites are expanded or kept in the tree, depending on the
    /// lowering rule of the definition in the plan. On most backends, the
    /// default lowering rule requires the use sites to be expanded by the
    /// rewrite stage `flm.userdefs.expand`. On the `latex-recomposed` backend,
    /// the default lowering rule requires the capability `flm.userdefs.kept`,
    /// under which the use sites stay in the tree, and writes each use site to
    /// the output, usually as a call of the definition. A program can select
    /// another lowering rule by name in its plan request. This is the default
    /// policy.
    #[default]
    PerPlan,
}

/// An `ExpandSet` is a set of [expansion policies](ExpandPolicy). The caller of
/// the [expand pass](super::expand) passes an `ExpandSet`, and the pass expands
/// only the use sites whose expansion policy is in the set. Inside the instance of
/// a `per-plan` definition that the pass expands, the set is
/// [`Both`](ExpandSet::Both) ([`within_instance`](ExpandSet::within_instance)).
///
/// The [`userdefs` feature](crate::stdlib::features::userdefs) runs the expand
/// pass in two rewrite stages: `flm.userdefs.expand-always` runs it with
/// [`Always`](ExpandSet::Always), and `flm.userdefs.expand` with
/// [`PerPlan`](ExpandSet::PerPlan). A lowering rule that expands a use site
/// left in the tree, such as `instantiate-at-lowering`, runs it with
/// [`Both`](ExpandSet::Both).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpandSet {
    /// The set that contains [`ExpandPolicy::Always`] alone.
    Always,
    /// The set that contains [`ExpandPolicy::PerPlan`] alone. The `always` use sites
    /// that an instance holds are expanded with it: the stage that expands the `always`
    /// use sites of a document runs before, and does not see them.
    PerPlan,
    /// The set that contains both policies.
    Both,
}

impl ExpandSet {
    /// Returns whether this set contains `policy`.
    pub fn includes(self, policy: ExpandPolicy) -> bool {
        match self {
            ExpandSet::Always => policy == ExpandPolicy::Always,
            ExpandSet::PerPlan => policy == ExpandPolicy::PerPlan,
            ExpandSet::Both => true,
        }
    }

    /// Returns the set of the policies that the expand pass expands inside the instance
    /// of a definition that a run with this set expands. For
    /// [`Always`](ExpandSet::Always), it is the same set: a plan that keeps the
    /// `per-plan` use sites keeps those that the template of an `always` definition
    /// holds too. For the other two sets, it is [`Both`](ExpandSet::Both), so that an
    /// instance of a `per-plan` definition holds no use site.
    pub fn within_instance(self) -> ExpandSet {
        match self {
            ExpandSet::Always => ExpandSet::Always,
            ExpandSet::PerPlan | ExpandSet::Both => ExpandSet::Both,
        }
    }
}

/// The result that an expansion hook returns for one use site.
#[derive(Debug)]
pub enum Expansion {
    /// The use site stays unchanged: the expand pass copies the node into the
    /// expanded tree, and then visits its children.
    Default,
    /// The nodes, built through the [`ExpandCx`], that replace the use site.
    /// The expand pass inserts them in order in place of the use site, without
    /// a wrapper node. An empty list removes the use site.
    ///
    /// The expand pass does not visit these nodes. The nodes that
    /// [`Expander::instantiate`] returns are already expanded.
    Emit(Vec<BuildId>),
}

/// The error type of [`Expand::expand`] and of the methods of [`Expander`]. An
/// `ExpandError` ends the expand pass, which then returns no tree
/// ([`ExpandFailure`](super::ExpandFailure)).
///
/// An `ExpandError` reports either content nested more deeply than the
/// [recursion guard](crate::lang::guard) allows, or a fault in a program, such
/// as a failure of an expansion hook. The expand pass reports the first case
/// as `flm.blocks.nesting-too-deep`, and every other case as
/// `flm.userdefs.expansion-failed`.
///
/// A problem at a use site is reported differently: the hook replaces the use
/// site by its literal source text with a diagnostic ([`Expander::recover`]),
/// and the expand pass continues.
///
/// The `?` operator converts a [`RestageError`] of an [`ExpandCx`] operation
/// and a [`NodeBuildError`] of its node builder into an `ExpandError`.
#[derive(Debug)]
pub enum ExpandError {
    /// An operation of the restage context ([`ExpandCx`]) failed, or the
    /// expansion of a nested use site failed. For instance, the [recursion
    /// guard](crate::lang::guard) stopped the traversal, or the node builder
    /// rejected the staged nodes.
    Restage(Box<RestageError<ExpandError>>),
    /// Building a node directly with the node builder of the [`ExpandCx`]
    /// failed.
    Build(NodeBuildError),
    /// Reading the value of an argument that is not content failed
    /// ([`ArgumentValueReader::read`]). For instance, the [recursion
    /// guard](crate::lang::guard) stopped the copy of the content of an item.
    ArgumentValue(ArgumentValueError),
    /// A placeholder of a template has no value at this instantiation, for
    /// instance because the placeholder bindings returned
    /// [`PlaceholderValue::Unresolvable`] for it.
    ///
    /// The function [`instantiate`](fn@super::instantiate) returns this error.
    /// [`Expander::instantiate`] reports it as a problem in the document
    /// (`flm.userdefs.bad-placeholder`), and does not return this error.
    /// An expansion hook receives this error from
    /// [`Expander::argument_values`], when the use leaves out an argument whose
    /// default value refers to an extra placeholder. It also receives this
    /// error when it instantiates a template by other means than the expander,
    /// for instance with the function `instantiate`.
    BadPlaceholder {
        /// The placeholder as written, without the leading `#`, for instance
        /// `1` or `body`.
        reference: String,
    },
    /// The code of the expansion hook failed, for instance because a template
    /// that the hook compiles when the registry is built is missing.
    Hook {
        /// The description of the failure. The message of the error is
        /// `<detail> [in an expansion hook]`. Therefore, write `detail` as a
        /// complete message, with a capital letter first and no final period,
        /// for instance `"Missing compiled template"`.
        detail: String,
    },
}

impl ExpandError {
    /// Returns the description of the limit that the [recursion
    /// guard](crate::lang::guard) reached, if this error reports that the guard
    /// stopped the traversal. Returns `None` otherwise.
    ///
    /// The error of the guard can be wrapped in nested
    /// [`Restage`](ExpandError::Restage) errors at any depth.
    pub fn descent_refusal(&self) -> Option<&str> {
        match self {
            ExpandError::Restage(error) => match &**error {
                RestageError::DescentLimitExceeded { detail, .. } => Some(detail),
                RestageError::Visitor(inner) => inner.descent_refusal(),
                _ => None,
            },
            ExpandError::ArgumentValue(ArgumentValueError::Copy(CopyError::NestingTooDeep { detail })) => {
                Some(detail)
            }
            _ => None,
        }
    }

    /// Returns the placeholder without a value, as written without the leading
    /// `#`, if this error is a [`BadPlaceholder`](ExpandError::BadPlaceholder)
    /// error. Returns `None` otherwise.
    ///
    /// The `BadPlaceholder` error can be wrapped in nested
    /// [`Restage`](ExpandError::Restage) errors at any depth. For instance, the
    /// function [`instantiate`](fn@super::instantiate) wraps it in this way for a
    /// placeholder inside the branch of a conditional or inside a default value.
    pub fn bad_placeholder(&self) -> Option<&str> {
        match self {
            ExpandError::BadPlaceholder { reference } => Some(reference),
            ExpandError::Restage(error) => match &**error {
                RestageError::Visitor(inner) => inner.bad_placeholder(),
                _ => None,
            },
            _ => None,
        }
    }
}

impl From<RestageError<ExpandError>> for ExpandError {
    fn from(error: RestageError<ExpandError>) -> ExpandError {
        ExpandError::Restage(Box::new(error))
    }
}

impl From<ArgumentValueError> for ExpandError {
    fn from(error: ArgumentValueError) -> ExpandError {
        ExpandError::ArgumentValue(error)
    }
}

impl From<NodeBuildError> for ExpandError {
    fn from(error: NodeBuildError) -> ExpandError {
        ExpandError::Build(error)
    }
}

impl fmt::Display for ExpandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            // The error that a visitor returned is written without techy's
            // prefix for visitor errors, so that the message is the message of
            // the innermost error.
            ExpandError::Restage(error) => match &**error {
                RestageError::Visitor(inner) => write!(f, "{inner}"),
                other => write!(f, "{other}"),
            },
            ExpandError::Build(error) => write!(f, "Failed to build the expanded nodes: {error}"),
            ExpandError::ArgumentValue(error) => write!(f, "Failed to read the value of an argument: {error}"),
            ExpandError::BadPlaceholder { reference } => {
                write!(f, "Missing value for placeholder ‘#{reference}’")
            }
            ExpandError::Hook { detail } => write!(f, "{detail} [in an expansion hook]"),
        }
    }
}

impl std::error::Error for ExpandError {}

/// The aspect that rewrites the use sites of an element during the [expand
/// pass](super::expand). An implementation of `Expand` is called an *expansion
/// hook*.
///
/// Attach an expansion hook to an element by its trait-object type, like every
/// aspect, for instance with
/// `ElementSpec::new(name).with::<dyn Expand>(Arc::new(hook))`
/// ([`ElementSpec::with`](crate::model::element::ElementSpec::with)). To attach
/// an expansion hook of your own to the element of a user definition, use
/// [`UserDefinition::element_def_with`](super::UserDefinition::element_def_with).
///
/// The standard expansion hook is [`UserDefinition`](super::UserDefinition),
/// which instantiates the template of a user definition at each use site.
pub trait Expand: Send + Sync {
    /// Returns the expansion policy of the use sites of this element. The
    /// default implementation returns [`ExpandPolicy::PerPlan`].
    fn policy(&self) -> ExpandPolicy {
        ExpandPolicy::PerPlan
    }

    /// Expands the use site `node`: returns the nodes that replace it, or
    /// leaves it unchanged ([`Expansion`]).
    ///
    /// The expand pass calls this method at each node of this element, from the
    /// root of the tree down, if the policy of this hook is in the
    /// [`ExpandSet`] of the run. `node` is the use site in the input tree.
    /// `cx` is the context through which the hook builds the replacement nodes.
    /// `xp` provides the operations of the expand pass, for instance the
    /// instantiation of a compiled template ([`Expander`]).
    ///
    /// # Errors
    ///
    /// Return an [`ExpandError`] for a fault in the program, for instance
    /// [`ExpandError::Hook`] for a failure of the code of the hook, and pass on
    /// the errors of the methods of `cx` and `xp` with the `?` operator. The
    /// error ends the expand pass, which then returns no tree. Report a problem
    /// in the document with [`Expander::recover`] instead, and return the nodes
    /// that `recover` returns in [`Expansion::Emit`].
    fn expand(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut ExpandCx<'_>,
        xp: &mut dyn Expander,
    ) -> Result<Expansion, ExpandError>;
}

/// An `Expander` provides the operations of the expand pass to an expansion
/// hook at a use site.
///
/// With an `Expander`, a hook instantiates a compiled template at the use site
/// ([`instantiate`](Expander::instantiate)), reads the values of the arguments
/// of a definition ([`argument_values`](Expander::argument_values)), replaces
/// the use site by its literal source text and reports a problem
/// ([`recover`](Expander::recover)), or reports a diagnostic without replacing
/// anything ([`diagnose`](Expander::diagnose)). The expand pass implements this
/// trait, and passes itself to [`Expand::expand`].
pub trait Expander {
    /// Returns the current expansion depth: 0 at the top level of the tree, and
    /// one more within each template instance that the pass is expanding. For
    /// instance, a use site in the template of another use site has depth 1.
    fn depth(&self) -> usize;

    /// Returns the expansion depth limit
    /// ([`ExpandOptions::recursion_limit`](super::ExpandOptions::recursion_limit)).
    /// [`Expander::instantiate`] enforces this limit.
    fn recursion_limit(&self) -> usize;

    /// Instantiates `template` at the use site `site` with the placeholder
    /// values of `bindings`, expands the result, and returns the nodes that
    /// replace the use site. A hook usually returns these nodes in
    /// [`Expansion::Emit`].
    ///
    /// The instantiation replaces each placeholder by the value that `bindings`
    /// returns for it, each conditional by the branch that its test selects,
    /// and each loop by a copy of its body for each item. Content written at
    /// the use site is inserted as the parser read it, and is not parsed again.
    /// The nodes of the template are copied onto a new source created for this
    /// use site: this source contains the text of the template and records the
    /// position of the use site. The method then expands the instance one level
    /// deeper, so that the use sites in the template and in the substituted
    /// content are expanded too.
    ///
    /// Two problems in the document are reported at the use site. In both
    /// cases, the method replaces the use site by its literal source text and
    /// returns this replacement:
    ///
    /// - The expansion depth has reached the limit
    ///   ([`recursion_limit`](Expander::recursion_limit)). The method checks the
    ///   limit before any other work, and reports
    ///   `flm.userdefs.recursion-limit`.
    /// - A placeholder has no value ([`PlaceholderValue::Unresolvable`]),
    ///   anywhere in the template, including inside the branch of a conditional
    ///   or inside a default value. The method reports
    ///   `flm.userdefs.bad-placeholder`.
    ///
    /// A placeholder whose value is a list or a map that its place does not
    /// accept is reported at the use site too (`flm.userdefs.unwritable-value`), and so
    /// are a text or a truth value inside a formula, in a language that states
    /// no command for it (`flm.userdefs.text-in-formula`), and a placeholder
    /// whose [function](super::function) returns an error
    /// (`flm.userdefs.placeholder-function-failed`). The method writes nothing
    /// in place of this placeholder, and still returns the instantiated
    /// template. Content or a text that a conditional `\IfBoolean…` tests and that is
    /// not a truth value is reported at the use site as well
    /// (`flm.userdefs.bad-truth-value`), and the test does not hold.
    ///
    /// # Errors
    ///
    /// Returns an [`ExpandError`], which ends the expand pass, if the recursion
    /// guard stops the traversal, if building a node fails, or if an expansion
    /// hook within the instance fails.
    fn instantiate(
        &mut self,
        cx: &mut ExpandCx<'_>,
        site: NodeRef<'_, Flm>,
        template: &CompiledTemplate,
        bindings: &dyn PlaceholderBindings,
    ) -> Result<Vec<BuildId>, ExpandError>;

    /// Returns the value of each argument and of the body at the use site `site` of a
    /// definition, whose templates for the parsing mode of `site` are `variant`. A hook
    /// computes the value of an [extra placeholder](super::Definition::extra_placeholders)
    /// from them.
    ///
    /// The values are those of
    /// [`ModeVariant::argument_values`](super::ModeVariant::argument_values), read under the
    /// recursion guard of the expand pass. The problems that this function reports are reported
    /// at the use site.
    ///
    /// # Errors
    ///
    /// Returns [`ExpandError::BadPlaceholder`] when the use site leaves out an argument whose
    /// default value refers to an extra placeholder. This is a problem in the document: a hook
    /// reports it with [`recover`](Expander::recover)
    /// ([`bad_placeholder`](ExpandError::bad_placeholder) gives the reference). Any other
    /// [`ExpandError`] ends the expand pass.
    fn argument_values(
        &mut self,
        site: NodeRef<'_, Flm>,
        variant: &ModeVariant,
    ) -> Result<ArgumentValues, ExpandError>;

    /// Reports a problem in the document at the use site `site`: records
    /// `diagnostic`, and returns a text node that contains the literal source
    /// text of the use site, to replace the use site.
    ///
    /// The text node has the span of the use site, so its position in the
    /// document is the position of the use site.
    ///
    /// # Errors
    ///
    /// Returns [`ExpandError::Build`] if building the text node fails. This
    /// error ends the expand pass.
    fn recover(
        &mut self,
        cx: &mut ExpandCx<'_>,
        site: NodeRef<'_, Flm>,
        diagnostic: FlmDiagnostic,
    ) -> Result<Vec<BuildId>, ExpandError>;

    /// Records `diagnostic` without replacing the use site. Use it to report a
    /// condition at a use site that the hook leaves unchanged
    /// ([`Expansion::Default`]).
    fn diagnose(&mut self, diagnostic: FlmDiagnostic);

    /// Returns the built language with which the tree was parsed. A hook needs
    /// it to compile a template that it computes at the use site
    /// ([`compile_template_with`](super::compile_template_with)).
    fn lang(&self) -> &BuiltLang;
}

/// The value of one placeholder at one instantiation of a template, as
/// [`PlaceholderBindings::value`] returns it.
///
/// The value also determines the outcome of the conditionals that test the
/// placeholder. `\IfProvided…`, which tests an argument or the body, holds only for
/// [`Provided`](PlaceholderValue::Provided), [`Marker`](PlaceholderValue::Marker) and
/// [`ProvidedArgument`](PlaceholderValue::ProvidedArgument). `\IfNoValue…` holds only for
/// [`NoValue`](PlaceholderValue::NoValue). `\IfBoolean…` holds for
/// [`Marker`](PlaceholderValue::Marker). Otherwise, `\IfBoolean…` and `\ifblank` read the
/// content that is substituted for the placeholder, or the data itself for
/// [`Data`](PlaceholderValue::Data) and for the value of an argument that is not content
/// ([`ConditionalTest`](super::template::ConditionalTest) states the answers).
///
/// A placeholder can have a path below its name (`#{author.0.name}`). The bindings
/// return the value of the name, and the instantiation follows the path. A path
/// leads somewhere in a [`Data`](PlaceholderValue::Data) value and in the value of an
/// argument that is not content; below any other value it leads to no value. The
/// conditionals test what the path leads to.
#[derive(Debug, Clone, Copy)]
pub enum PlaceholderValue<'a> {
    /// The placeholder has no value, and nothing is substituted. For an
    /// argument, this means that the use site leaves the argument out and that
    /// the argument has no default value, like the `-NoValue-` of LaTeX's
    /// `xparse` package.
    NoValue,
    /// Nodes that are substituted as they are, with their own positions in
    /// their sources. These nodes are usually the content of an argument or of
    /// the body written at the use site. They can also be any other nodes that
    /// live for the lifetime `'a`, such as the nodes of a tree that an
    /// expansion hook built.
    Provided(NodeSlice<'a, Flm>),
    /// The nodes of a marker that the use site writes, such as the star of `\section*`
    /// ([`ArgStdKind::Star`](crate::lang::mint::ArgStdKind::Star),
    /// [`ArgStdKind::Marker`](crate::lang::mint::ArgStdKind::Marker)). They are substituted
    /// as those of [`Provided`](PlaceholderValue::Provided) are. The value is separate because
    /// `\IfBoolean…` holds for a written marker, whatever its characters.
    Marker(NodeSlice<'a, Flm>),
    /// An argument that the use site writes and whose value is not content
    /// ([`FlmArgumentParser::value_reader`](crate::lang::mint::FlmArgumentParser::value_reader)).
    /// The instantiation reads its value with `reader`, and follows the path of the
    /// placeholder in it. It substitutes what it finds there as it does for
    /// [`Data`](PlaceholderValue::Data) without a written form.
    ProvidedArgument {
        /// The use site.
        site: NodeRef<'a, Flm>,
        /// The position of the argument at the use site, counting from zero.
        index: usize,
        /// The reader of the value, which the kind of the argument states.
        reader: &'a dyn ArgumentValueReader,
    },
    /// A compiled template that is instantiated in place of the placeholder,
    /// with its own placeholders replaced in turn. This is the value of an
    /// argument that the use site leaves out and that has a default value. The
    /// default value of an argument whose value is not content is read with the
    /// reader of the argument, as [`ProvidedArgument`](PlaceholderValue::ProvidedArgument)
    /// is.
    Default(&'a CompiledTemplate),
    /// Content that an expansion hook computed, as a finished tree: the
    /// children of the root of the tree are substituted, with their own
    /// positions in their sources.
    ///
    /// The instantiation evaluates the conditionals in these nodes. A
    /// placeholder in these nodes has no value: the use site is then replaced
    /// by its literal source text and reported with
    /// `flm.userdefs.bad-placeholder`. To give values to the placeholders of
    /// computed content, return a compiled template in
    /// [`Default`](PlaceholderValue::Default).
    Tree(&'a NodeTree<Flm>),
    /// A value of any type: content, a truth value, a number, a text, a list or a
    /// map. The instantiation follows the path of the placeholder in this value, and
    /// substitutes what it finds there:
    ///
    /// | The value | Substituted for the placeholder |
    /// |---|---|
    /// | [`Absent`](TemplateValue::Absent) | nothing, as for [`NoValue`](PlaceholderValue::NoValue) |
    /// | [`Content`](TemplateValue::Content) | its nodes, as for [`Tree`](PlaceholderValue::Tree) |
    /// | [`Text`](TemplateValue::Text) | its characters |
    /// | [`Bool`](TemplateValue::Bool), [`Number`](TemplateValue::Number) | its characters: `true`, `false`, `3` |
    /// | [`List`](TemplateValue::List), [`Map`](TemplateValue::Map) | nothing, with the Error `flm.userdefs.unwritable-value` |
    ///
    /// In a formula, the characters of a text and of a truth value are the argument of the
    /// text command of the language
    /// ([`BuiltLang::template_text_command`](crate::lang::BuiltLang::template_text_command)).
    ///
    /// A placeholder that stands alone as an entry of an argument that is a list is replaced by the
    /// [entries](mod@super::instantiate#entries-of-a-list) that its value gives.
    ///
    /// Bindings that give a value a *written form*
    /// ([`PlaceholderBindings::written_form`]) have this form substituted instead,
    /// except for an absent value and in place of such an entry.
    Data(&'a TemplateValue),
    /// The substitution argument of the placeholder (the content between the
    /// brackets of `#[…]{name}`), as parsed in the template. Its nodes are
    /// copied like the other nodes of the template, so in the expanded tree
    /// they have positions in the source created for this use site. If the
    /// placeholder has no substitution argument, nothing is substituted.
    ///
    /// This variant exists because [`PlaceholderBindings::value`] receives the
    /// nodes of the substitution argument only for the duration of the call.
    /// The bindings therefore cannot return these nodes in
    /// [`Provided`](PlaceholderValue::Provided), whose nodes must live for the
    /// lifetime `'a`.
    Substitution,
    /// The bindings cannot give this placeholder a value. For instance,
    /// [`DefinitionBindings`](super::DefinitionBindings) return `Unresolvable`
    /// for an extra placeholder, whose value only an expansion hook computes.
    ///
    /// [`Expander::instantiate`] then replaces the use site by its literal
    /// source text and reports `flm.userdefs.bad-placeholder`. The function
    /// [`instantiate`](fn@super::instantiate) returns
    /// [`ExpandError::BadPlaceholder`].
    Unresolvable,
}

/// Placeholder bindings return the value of each placeholder of a template at
/// one instantiation, for instance at one use site of a user definition.
///
/// When a template is compiled, each placeholder is resolved to its target
/// ([`PlaceholderTarget`]): an argument, the body, an extra placeholder whose
/// value an expansion hook or a feature computes, or the variable of a loop
/// `\Foreach`. During an instantiation, the loop gives its variable the value,
/// and the bindings return the value of every other target.
///
/// The library provides three kinds of placeholder bindings:
///
/// - [`DefinitionBindings`](super::DefinitionBindings) return the values of
///   the arguments and of the body at a use site of a user definition, and the
///   default values of the arguments that the use site leaves out.
/// - [`ExtraValues::over`](super::ExtraValues::over) returns bindings that give
///   the values that an expansion hook computed to the extra placeholders, and
///   pass every other placeholder to other bindings, usually
///   `DefinitionBindings`.
/// - [`ValueBindings`](super::ValueBindings) give each extra placeholder a
///   finished tree or another value. Use them for a template without arguments
///   or body that a feature instantiates itself with
///   [`instantiate`](fn@super::instantiate), for instance in a lowering rule.
pub trait PlaceholderBindings {
    /// Returns the value of the placeholder target `target` at this
    /// instantiation.
    ///
    /// `substitution` contains the nodes of the substitution argument of the
    /// placeholder (`#[…]{name}`), as parsed in the template, if one is
    /// written. The bindings of an extra placeholder can select the value with
    /// it; for instance, [`ExtraValues`](super::ExtraValues) stores each value
    /// under the name of the placeholder and the text of the substitution
    /// argument. A placeholder of an argument or of the body never has a
    /// substitution argument: the template compiler reads its bracket as the
    /// name of a [function](super::function). A reference given to a function
    /// has none either.
    ///
    /// The nodes of `substitution` are borrowed only for the duration of the
    /// call, so they cannot be returned in
    /// [`PlaceholderValue::Provided`]. To substitute them, return
    /// [`PlaceholderValue::Substitution`].
    ///
    /// The instantiation can call this method several times for the same
    /// placeholder, for instance once for a conditional that tests the
    /// placeholder and once to substitute it.
    fn value<'a>(
        &'a self,
        target: &PlaceholderTarget,
        substitution: Option<NodeSlice<'_, Flm>>,
    ) -> PlaceholderValue<'a>;

    /// Returns the *written form* of a value: the content that is substituted for a
    /// placeholder whose value the bindings give as
    /// [`Data`](PlaceholderValue::Data). The default implementation returns `None`:
    /// the value then has no written form, and the instantiation substitutes what
    /// the table of [`PlaceholderValue::Data`] states.
    ///
    /// `target` and `path` designate the value: the name of the placeholder, and the
    /// steps below it. For the variable of a loop `\Foreach`, they designate the item in the
    /// value to which the list of the loop refers: the placeholder `#{a.name}` in the item at
    /// position 1 of `\Foreach{a}{#{author}}{…}` gives the target `author` and the path
    /// `1`, `name`. `at` is the position of the placeholder in the template, the
    /// position to give to a node that stands for the value. The children of the
    /// root of the returned tree are substituted, like those of a
    /// [`Tree`](PlaceholderValue::Tree).
    ///
    /// The instantiation calls this method for every value that is not absent, to
    /// substitute the value, except where the placeholder stands alone as an
    /// [entry](mod@super::instantiate#entries-of-a-list) of an argument that is a list:
    /// the value itself gives the entries there. A conditional tests the value itself,
    /// not its written form, and a [placeholder function](super::function) receives the
    /// value itself. Implement it when a list or a map can be written, for instance as a
    /// node that a command reads. Bindings whose
    /// [`value`](PlaceholderBindings::value) passes a target to other bindings pass
    /// it to them in this method too.
    ///
    /// # Errors
    ///
    /// Return an [`ExpandError`] for a fault in the program, for instance when the
    /// content cannot be built. The error ends the instantiation.
    fn written_form(
        &self,
        target: &PlaceholderTarget,
        path: &[String],
        at: &FlmSpan,
    ) -> Result<Option<Arc<NodeTree<Flm>>>, ExpandError> {
        let _ = (target, path, at);
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_per_plan_set_excludes_always_definitions() {
        assert!(!ExpandSet::PerPlan.includes(ExpandPolicy::Always));
        assert!(ExpandSet::PerPlan.includes(ExpandPolicy::PerPlan));
    }

    #[test]
    fn the_both_set_includes_every_policy() {
        assert!(ExpandSet::Both.includes(ExpandPolicy::Always));
        assert!(ExpandSet::Both.includes(ExpandPolicy::PerPlan));
    }

    #[test]
    fn the_default_policy_is_per_plan() {
        assert_eq!(ExpandPolicy::default(), ExpandPolicy::PerPlan);
    }
}
