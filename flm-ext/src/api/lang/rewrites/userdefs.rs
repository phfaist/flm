//! Mirrors [`flm_core::lang::rewrites::userdefs`]: user definitions, their
//! expansion hook, and the expander a hook stages its replacement through;
//! and the templates a handler compiles itself. A template language and a
//! compiled template are durable: the token that names one is plain data,
//! valid on every engine instance and every thread for the life of the
//! durable table of the feature that made it (one table per feature and
//! registry), and stale under another registry. A handler need not keep the
//! token: a second [`compile_template_with`] with an equal specification
//! answers the same token without compiling again.

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use flm_core::lang::rewrites::userdefs::{
    instantiate as core_instantiate, position_of, template::ExtraPlaceholder as CoreExtraPlaceholder, CompiledTemplate as CoreCompiledTemplate,
    ArgumentValues as CoreArgumentValues, ExtraValues as CoreExtraValues,
    PlaceholderBindings as CorePlaceholderBindings, PlaceholderVocabulary as CorePlaceholderVocabulary,
    Shape as CoreShape, StatedShape, TemplateSpec as CoreTemplateSpec, TemplateValue as CoreTemplateValue,
    UserDefinition as CoreUserDefinition, ValueBindings as CoreValueBindings,
};
use flm_core::lang::copy::{copy_run_into_value, ValueContent};
use flm_core::lang::guard::on_worker_thread;
use flm_core::lang::{Flm, FlmDiagnostics, GuardPolicy};
use flm_core::techy::core::node::{BuildId, NodeRef, NodeTree};

use crate::adapter::durable::{DurableTemplateFacade, DurableToken};
use crate::adapter::expand::{condition_error, DefinitionBindingsFacade, LayeredBindingsFacade, ModeVariantFacade};
use crate::adapter::node::{NodeFacade, TreeFacade};
use crate::api::lang::mint::{ElementDef, Mode};
use crate::api::lang::BuiltLang;
use crate::api::techy::error::Diagnostic;
use crate::api::techy::node::{Node, Tree};
use crate::runtime::ExtError;
use crate::sealed::{CompiledTemplateCore, ExpandCxCore, ExpanderCore, ModeVariantCore, PlaceholderBindingsCore, Token};

pub use flm_core::lang::rewrites::userdefs::{
    Definition, DefinitionKind, DefinitionModes, ExpandPolicy, PlaceholderTarget,
};

/// Mirrors [`Expand`](flm_core::lang::rewrites::userdefs::Expand): the
/// expansion hook of an element, which an extension implements and attaches
/// with [`Aspect::Expand`](crate::api::model::element::Aspect::Expand).
///
/// What differs: the node, the context and the expander are the extension
/// API's façades; errors are [`ExtError`], and an `Err` is the handler's
/// failure: the adapter recovers the use site as its literal text, with an
/// error diagnostic. The exception: once a façade method
/// ([`Expander::instantiate`], [`Expander::argument_values`],
/// [`Expander::recover`], [`ExpandCx::stage_chars`]) has answered
/// [`ExtError::Core`] of kind `expand`, the pass ends with that failure,
/// whatever the hook answers next (as `flm-core`'s pass does when a hook
/// propagates its [`ExpandError`](flm_core::lang::rewrites::userdefs::ExpandError)).
pub trait Expand: Send + Sync {
    /// Mirrors [`Expand::policy`](flm_core::lang::rewrites::userdefs::Expand::policy).
    fn policy(&self) -> ExpandPolicy {
        ExpandPolicy::PerPlan
    }

    /// Mirrors [`Expand::expand`](flm_core::lang::rewrites::userdefs::Expand::expand):
    /// decides what the use site `node` becomes. What differs: the node's
    /// tree and the three borrows share one lifetime, the call's `'c`, so that
    /// a binding can lend all three into one
    /// [`CallTable<'c>`](crate::adapter::handles::CallTable); the nodes the
    /// use site answers live for the whole call.
    ///
    /// # Errors
    ///
    /// The handler's failure; the adapter recovers the use site, unless a
    /// façade method answered [`ExtError::Core`] of kind `expand` during the
    /// call: the pass then ends, whatever the hook answers.
    fn expand<'c>(
        &self,
        node: &'c dyn Node<'c>,
        cx: &'c mut dyn ExpandCx,
        xp: &'c mut dyn Expander,
    ) -> Result<Expansion, ExtError>;
}

/// Mirrors [`Expansion`](flm_core::lang::rewrites::userdefs::Expansion): what
/// a hook decided about one use site. What differs: the staged nodes are
/// [`Staged`] values, and [`Emit`](Expansion::Emit) may name only nodes
/// staged during the same call of the hook (by [`ExpandCx::stage_chars`],
/// [`Expander::instantiate`] or [`Expander::recover`]), each at most once;
/// any other answer is the hook's failure, and the adapter recovers the use
/// site (`flm-core`'s pass would end on it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expansion {
    /// Leave the node as it is.
    Default,
    /// These staged nodes stand in for the use site (an empty list drops it).
    Emit(Vec<Staged>),
}

/// Mirrors techy's [`BuildId`]: a node
/// staged during one call of an expansion hook, or of a lowering rule's body
/// ([`Lower`](crate::api::core::lowering::Lower)). Only the adapter makes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Staged(pub(crate) BuildId);

/// Mirrors [`Expander`](flm_core::lang::rewrites::userdefs::Expander): the
/// expand pass, as a hook sees it.
///
/// What differs: the façades in place of `flm-core`'s objects; the diagnostic
/// is the extension API's [`Diagnostic`], placed at the use site unless it
/// has a place of its own; [`diagnose`](Expander::diagnose) answers a
/// `Result`.
///
/// The trait is sealed: the adapter alone implements it.
pub trait Expander: ExpanderCore {
    /// Mirrors [`Expander::depth`](flm_core::lang::rewrites::userdefs::Expander::depth).
    fn depth(&self) -> usize;

    /// Mirrors [`Expander::recursion_limit`](flm_core::lang::rewrites::userdefs::Expander::recursion_limit).
    fn recursion_limit(&self) -> usize;

    /// Mirrors [`Expander::lang`](flm_core::lang::rewrites::userdefs::Expander::lang):
    /// the built language the expansion runs under, which a hook compiles a
    /// template it computed at the use site against
    /// ([`compile_template_with`]). What differs: a façade with no method of
    /// its own, borrowing the expander; it carries the durable table of the
    /// hook's feature.
    fn lang(&self) -> Box<dyn BuiltLang + '_>;

    /// Mirrors [`Expander::instantiate`](flm_core::lang::rewrites::userdefs::Expander::instantiate):
    /// stages `template` with `bindings` at the use site `site`. What differs:
    /// `cx` and `site` must be the ones lent to the running hook; `template`
    /// is a definition's variant's template or default value
    /// ([`ModeVariant::template`], [`ModeVariant::defaults`]) or a durable
    /// one ([`compile_template_with`]), and `bindings` the use site's
    /// ([`DefinitionBindings::new`]), values ([`ValueBindings`]), or computed
    /// values laid over other bindings ([`ExtraValues::over`]).
    ///
    /// # Errors
    ///
    /// `cx` or `site` was not lent to this call, or a façade is not one the
    /// adapter made ([`ExtError::Argument`]); the pass fails
    /// ([`ExtError::Core`] of kind `expand`): the pass then ends with that
    /// failure, whatever the hook answers.
    fn instantiate(
        &mut self,
        cx: &mut dyn ExpandCx,
        site: &dyn Node<'_>,
        template: &dyn CompiledTemplate,
        bindings: &dyn PlaceholderBindings,
    ) -> Result<Vec<Staged>, ExtError>;

    /// Mirrors [`Expander::recover`](flm_core::lang::rewrites::userdefs::Expander::recover):
    /// reports `diagnostic` and stages the use site's literal text. What
    /// differs: the diagnostic is data.
    ///
    /// # Errors
    ///
    /// As [`instantiate`](Expander::instantiate) (after an [`ExtError::Core`]
    /// of kind `expand`, the pass ends, whatever the hook answers); the
    /// diagnostic's data cannot cross ([`ExtError::Value`]).
    fn recover(&mut self, cx: &mut dyn ExpandCx, site: &dyn Node<'_>, diagnostic: Diagnostic) -> Result<Vec<Staged>, ExtError>;

    /// Mirrors [`Expander::argument_values`](flm_core::lang::rewrites::userdefs::Expander::argument_values):
    /// the value of each argument and of the body at the use site `site` of the definition
    /// that `variant` belongs to ([`ArgumentValues`]). They are the values that a conditional,
    /// a loop `\Foreach` and a placeholder function of the definition's template read. A hook
    /// computes the value of an extra placeholder from them, and lays it over the bindings
    /// with [`ExtraValues::value`].
    ///
    /// The value of a default is its template instantiated for this use. A default that refers
    /// to another argument holds the value of that argument in this use. A placeholder
    /// function in a default is called for this reading, and is called again when the
    /// definition's template is instantiated.
    ///
    /// # Errors
    ///
    /// `site` is not the use site lent to this call ([`ExtError::Argument`]). The use site
    /// leaves out an argument whose default refers to an extra placeholder, which has no value
    /// here: [`ExtError::Core`] of kind `flm.userdefs.bad-placeholder`. The pass fails
    /// ([`ExtError::Core`] of kind `expand`): the pass then ends with that failure, whatever
    /// the hook answers.
    fn argument_values<'t>(&mut self, site: &dyn Node<'_>, variant: &dyn ModeVariant) -> Result<ArgumentValues<'t>, ExtError>;

    /// Mirrors [`Expander::diagnose`](flm_core::lang::rewrites::userdefs::Expander::diagnose):
    /// reports `diagnostic` and keeps the node. What differs: the diagnostic is
    /// data, and the method answers a `Result`, since the data may hold a
    /// value that cannot cross.
    ///
    /// # Errors
    ///
    /// The diagnostic's data cannot cross ([`ExtError::Value`]); nothing is
    /// reported then.
    fn diagnose(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError>;
}

/// Mirrors [`ExpandCx`](flm_core::lang::rewrites::userdefs::ExpandCx), techy's
/// restage context at a use site.
///
/// What differs: the context is opaque but for one method,
/// [`stage_chars`](ExpandCx::stage_chars), the staging of computed text (the
/// composite the expander's own recovery performs); the restage context has
/// no mirror yet.
///
/// The trait is sealed: the adapter alone implements it.
pub trait ExpandCx: ExpandCxCore {
    /// Stages one characters node holding `text`, spanned to the use site and
    /// in the use site's parsing state: the calls
    /// [`Expander::recover`](flm_core::lang::rewrites::userdefs::Expander::recover)
    /// makes to stage the site's text, with `text` in its place.
    ///
    /// # Errors
    ///
    /// The staging fails ([`ExtError::Core`] of kind `expand`): the pass then
    /// ends with that failure, whatever the hook answers.
    fn stage_chars(&mut self, text: &str) -> Result<Staged, ExtError>;

    /// No flm-core counterpart: the user definition registered with the
    /// element whose hook is running, or `None` for an element declared in the
    /// data form (an [`ElementDef`] not made by
    /// [`UserDefinition::element_def_with`]).
    ///
    /// A Rust hook owns its definition and needs nothing more; a hook written
    /// in a scripting language can hold the definition it made while
    /// registering only as an object of that call, unusable in every later
    /// call. This method hands the hook the registered definition, the one
    /// whose templates were compiled when the language was built, so that the
    /// hook can instantiate them ([`UserDefinition::variant_for_use`]). The
    /// value answered owns the definition.
    fn definition(&self) -> Option<UserDefinition>;
}

/// Mirrors [`UserDefinition`](flm_core::lang::rewrites::userdefs::UserDefinition):
/// a definition shared by its element, its hook and the late-init hook that
/// compiles its templates. What differs: a value wrapping the shared
/// definition, and the methods below.
#[derive(Clone)]
pub struct UserDefinition {
    pub(crate) definition: Arc<CoreUserDefinition>,
}

impl UserDefinition {
    /// Mirrors [`UserDefinition::new`](flm_core::lang::rewrites::userdefs::UserDefinition::new).
    pub fn new(definition: Definition) -> UserDefinition {
        UserDefinition { definition: CoreUserDefinition::new(definition) }
    }

    /// Mirrors [`UserDefinition::definition`](flm_core::lang::rewrites::userdefs::UserDefinition::definition).
    pub fn definition(&self) -> &Definition {
        self.definition.definition()
    }

    /// Mirrors [`UserDefinition::element_def`](flm_core::lang::rewrites::userdefs::UserDefinition::element_def):
    /// the declaration of the definition's element, expanded by the
    /// definition's own hook. What differs: the value holds what it was given
    /// (the definition, `owner`, `element_name`); the `flm-core` declaration is
    /// made when [`FeatureBuilder::element`](crate::api::core::registry::FeatureBuilder::element)
    /// registers it, which also has the definition's templates compiled once
    /// the language is built.
    pub fn element_def(&self, owner: &str, element_name: &str) -> ElementDef {
        ElementDef::from_helper(Arc::clone(&self.definition), owner, element_name, None)
    }

    /// Mirrors [`UserDefinition::element_def_with`](flm_core::lang::rewrites::userdefs::UserDefinition::element_def_with):
    /// the declaration of the definition's element, expanded by `hook`. What
    /// differs: as [`element_def`](UserDefinition::element_def); the hook is
    /// the extension API's, and the registration wraps it for `flm-core`
    /// together with the name of the package that registers it.
    pub fn element_def_with(&self, owner: &str, element_name: &str, hook: Arc<dyn Expand>) -> ElementDef {
        ElementDef::from_helper(Arc::clone(&self.definition), owner, element_name, Some(hook))
    }

    /// Mirrors [`UserDefinition::variant_for_use`](flm_core::lang::rewrites::userdefs::UserDefinition::variant_for_use):
    /// the definition's variant for the mode of the use site `node`. What
    /// differs: the variant is a façade that owns the definition's `Arc` and
    /// the mode, and resolves the `flm-core` variant when the adapter needs it;
    /// it borrows nothing, so it may outlive this value.
    ///
    /// # Errors
    ///
    /// The definition has no valid variant for that mode: a `BadDefinition`,
    /// as [`ExtError::Core`] whose `kind` is the condition's identifier
    /// (`flm.userdefs.bad-definition`), whose `detail` is its message and
    /// whose `data` is its data.
    pub fn variant_for_use(&self, node: &dyn Node<'_>) -> Result<Box<dyn ModeVariant>, ExtError> {
        let site = node.core_node_ref(Token::new());
        match self.definition.variant_for_use(&site) {
            Ok(variant) => {
                let mode = site.parsing_state().mode();
                Ok(Box::new(ModeVariantFacade::new(Arc::clone(&self.definition), mode, &variant)))
            }
            Err(condition) => Err(condition_error(&condition)),
        }
    }
}

impl fmt::Debug for UserDefinition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("UserDefinition").field(self.definition.definition()).finish()
    }
}

/// Mirrors [`ModeVariant`](flm_core::lang::rewrites::userdefs::ModeVariant):
/// a definition's compiled templates for one mode. What differs: a façade with
/// the methods [`template`](ModeVariant::template) and
/// [`defaults`](ModeVariant::defaults), owning the definition's `Arc` and the
/// mode.
///
/// The trait is sealed: the adapter alone implements it.
pub trait ModeVariant: ModeVariantCore {
    /// Mirrors [`ModeVariant::template`](flm_core::lang::rewrites::userdefs::ModeVariant::template).
    /// What differs: the template is a façade that shares the `flm-core`
    /// template with the variant; it borrows nothing of the variant.
    fn template(&self) -> Box<dyn CompiledTemplate>;

    /// Mirrors [`ModeVariant::defaults`](flm_core::lang::rewrites::userdefs::ModeVariant::defaults):
    /// the compiled default values of the optional arguments, with their
    /// argument indices, in increasing order of index. What differs: a list;
    /// each default value is a template façade that shares, as
    /// [`template`](ModeVariant::template)'s does, the `flm-core` value with
    /// the variant.
    ///
    /// For a key-value argument or a comma-separated argument, the template holds
    /// one node, whose one argument is the default value.
    /// [`Expander::argument_values`] gives the value itself, for a use that leaves
    /// the argument out.
    fn defaults(&self) -> Vec<(usize, Box<dyn CompiledTemplate>)>;
}

/// Mirrors [`CompiledTemplate`](flm_core::lang::rewrites::userdefs::CompiledTemplate):
/// a compiled replacement text. What differs: a façade whose one method lists
/// the template's placeholders (`flm-core`'s reading of a loop,
/// [`CompiledTemplate::foreach`](flm_core::lang::rewrites::userdefs::CompiledTemplate::foreach),
/// has no mirror, and its reading of a function,
/// [`CompiledTemplate::function_call`](flm_core::lang::rewrites::userdefs::CompiledTemplate::function_call),
/// is the field [`PlaceholderRef::function`] of each reference that the function
/// is given); it is passed to [`Expander::instantiate`] and
/// [`instantiate`]. The adapter's façades are a definition's template or
/// default value, which shares the `flm-core` template with the definition's
/// variant, and a durable template ([`compile_template_with`]).
///
/// The trait is sealed: the adapter alone implements it.
pub trait CompiledTemplate: CompiledTemplateCore {
    /// Mirrors [`CompiledTemplate::placeholders`](flm_core::lang::rewrites::userdefs::CompiledTemplate::placeholders):
    /// every reference of the template, in the tree's storage order, those of a
    /// loop `\Foreach` included (its list, its join texts and its body), and those that
    /// a placeholder `#[f]{a, b}` gives to a function, in the order written, each with
    /// the name of the function. What differs: a list of [`PlaceholderRef`] values,
    /// which give each placeholder's substitution text and its function in place of its
    /// node.
    fn placeholders(&self) -> Vec<PlaceholderRef>;
}

/// Mirrors [`PlaceholderRef`](flm_core::lang::rewrites::userdefs::PlaceholderRef):
/// one reference of a compiled template ([`CompiledTemplate::placeholders`]): the one
/// that a placeholder `#{…}` holds, or one of those that a placeholder gives to a
/// function. A reference is a name and a path below it. What differs: `substitution` holds
/// the text of the substitution argument, as
/// [`CompiledTemplate::substitution_text`](flm_core::lang::rewrites::userdefs::CompiledTemplate::substitution_text)
/// gives it, where `flm-core`'s field says whether one is written; with the
/// name of an extra placeholder, that text is the key [`ExtraValues`] holds a
/// value under. `function` holds the name of the function that a reference is given
/// to, which `flm-core` states of the placeholder's node. Across a binding:
/// `{ written, target, path, substitution, function }`,
/// the target `{"argument": index}`, `"body"`, `{"extra": name}` or
/// `{"loop_variable": name}`, the path a list of texts, the substitution and the
/// function each a text or `null`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceholderRef {
    /// The reference as written, without the `#`, the braces and any bracket (`1`,
    /// `body`, `title`, `author.0.name`).
    pub written: String,
    /// What the name of its reference refers to.
    pub target: PlaceholderTarget,
    /// The path below the name, one entry per step (`0`, `name`); empty for a
    /// reference that is a name alone.
    pub path: Vec<String>,
    /// The text of the substitution argument (`#[…]{…}`): the source text
    /// between the brackets, with the whitespace around it removed; `None`
    /// when none is written, and for a reference given to a function.
    pub substitution: Option<String>,
    /// The name of the function that the reference is given to (`pair` for each of
    /// the two references of `#[pair]{a, b}`); `None` for a reference that is given to no
    /// function.
    ///
    /// The field does not show which references one placeholder gives to the function: the
    /// references of `#[pair]{a, b}` and those of `#[pair]{a}#[pair]{b}` have the same
    /// entries. A function applied to no reference (`#[f]{}`) has no entry at all.
    pub function: Option<String>,
}

/// Mirrors [`PlaceholderBindings`](flm_core::lang::rewrites::userdefs::PlaceholderBindings):
/// what a template's placeholders stand for at one use site. What differs:
/// opaque; the implementations are the use site's own bindings
/// ([`DefinitionBindings::new`]), the values of a template without a use
/// site ([`ValueBindings`]), and computed values laid over other bindings
/// ([`ExtraValues::over`]).
///
/// The trait is sealed: the adapter alone implements it.
pub trait PlaceholderBindings: PlaceholderBindingsCore {}

/// Mirrors [`DefinitionBindings`](flm_core::lang::rewrites::userdefs::DefinitionBindings):
/// the bindings of a use site's arguments to a definition's placeholders.
/// What differs: only its constructor, which answers the façade.
pub struct DefinitionBindings;

impl DefinitionBindings {
    /// Mirrors [`DefinitionBindings::new`](flm_core::lang::rewrites::userdefs::DefinitionBindings::new):
    /// the bindings of `site`'s arguments for `variant`. What differs: the
    /// bindings are a façade, which keeps an owned copy of the use site's node
    /// (so it lives as long as the site's tree) together with the definition's
    /// `Arc` and the mode, and builds `flm-core`'s bindings when
    /// [`Expander::instantiate`] asks.
    // The mirror of `flm-core`'s constructor, which answers the bindings; here
    // they are answered as the façade.
    #[allow(clippy::new_ret_no_self)]
    pub fn new<'t>(site: &dyn Node<'t>, variant: &dyn ModeVariant) -> Box<dyn PlaceholderBindings + 't> {
        Box::new(DefinitionBindingsFacade::new(site, variant))
    }
}

// --- templates compiled by a handler ---------------------------------------------------------

/// Mirrors [`Shape`](flm_core::lang::rewrites::userdefs::Shape): what is known
/// of the values of a name of a template when the template is compiled; the list
/// of a loop `\Foreach` must have the shape [`list`](Shape::List) or
/// [`unknown`](Shape::Unknown), or a [`one_of`](Shape::OneOf) that holds one of
/// them. The compiler checks this, and each step of a reference's path against the
/// shape of its name. The shape of the items of a loop's list is the shape of the
/// loop variable.
///
/// What differs: a shape is data, written out in full, where a
/// [`Stated`](flm_core::lang::rewrites::userdefs::Shape::Stated) shape of
/// `flm-core` is an object that answers questions. Two shapes are therefore
/// equal when they state the same, so that equal specifications name one
/// compiled template ([`compile_template_with`]). Across a binding:
/// `"content"`, `"scalar"`, `"unknown"`, `{"list": shape}`, `{"map": {key:
/// shape, …}}` or `{"one_of": [shape, …]}`.
///
/// The shape of a list of maps, each of which has the key `name`, whose value
/// is content:
///
/// ```
/// use std::collections::BTreeMap;
/// use flm_ext::api::lang::rewrites::userdefs::Shape;
///
/// let author = Shape::Map(BTreeMap::from([("name".to_string(), Shape::Content)]));
/// let authors = Shape::List(Box::new(author));
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub enum Shape {
    /// FLM content, or no value. A path below it is an error.
    #[default]
    Content,
    /// A truth value, a number or a text, or no value. A path below it is an
    /// error.
    Scalar,
    /// Nothing is known of the values. No step below them is checked.
    Unknown,
    /// A list, or no value: a step below it is a position, counted from 0, and
    /// leads to an item of the shape given.
    List(Box<Shape>),
    /// A map, or no value: a step below it is one of the keys given, and leads
    /// to a value of the shape given for the key. Any other key is an error; a
    /// map whose keys are not known has the shape [`Unknown`](Shape::Unknown).
    Map(BTreeMap<String, Shape>),
    /// A value of any one of the shapes given, such as one text or a list of
    /// texts. A step is an error when none of them has it.
    OneOf(Vec<Shape>),
}

impl Shape {
    /// The shape of a value of any one of the shapes `shapes`; `None` when
    /// there is none.
    fn one_of(shapes: impl Iterator<Item = Shape>) -> Option<Shape> {
        let mut shapes: Vec<Shape> = shapes.collect();
        match shapes.len() {
            0 | 1 => shapes.pop(),
            _ => Some(Shape::OneOf(shapes)),
        }
    }

    /// The shape of the values that the step `step` leads to, or `None` when no
    /// value of this shape has such a step.
    fn after(&self, step: &str) -> Option<Shape> {
        match self {
            Shape::Content | Shape::Scalar => None,
            Shape::Unknown => Some(Shape::Unknown),
            Shape::List(item) => position_of(step).map(|_| (**item).clone()),
            Shape::Map(entries) => entries.get(step).cloned(),
            Shape::OneOf(shapes) => Shape::one_of(shapes.iter().filter_map(|shape| shape.after(step))),
        }
    }

    /// The shape of the items of the lists of this shape, or `None` when the
    /// shape admits no list.
    fn item(&self) -> Option<Shape> {
        match self {
            Shape::Content | Shape::Scalar | Shape::Map(_) => None,
            Shape::Unknown => Some(Shape::Unknown),
            Shape::List(item) => Some((**item).clone()),
            Shape::OneOf(shapes) => Shape::one_of(shapes.iter().filter_map(Shape::item)),
        }
    }

    /// The shape that the `flm-core` shape `core` states. A shape stated by a type other than
    /// this one, which only code compiled against `flm-core` makes, is
    /// [`Unknown`](Shape::Unknown), because it cannot be written as data.
    pub(crate) fn from_core(core: &CoreShape) -> Shape {
        match core {
            CoreShape::Content => Shape::Content,
            CoreShape::Unknown => Shape::Unknown,
            CoreShape::Stated(stated) => {
                let stated: &dyn Any = &**stated;
                stated.downcast_ref().cloned().unwrap_or(Shape::Unknown)
            }
        }
    }
}

/// The `flm-core` shape that states the same, as
/// [`Definition::extra_placeholder_with_shape`] takes it.
impl From<Shape> for CoreShape {
    fn from(shape: Shape) -> CoreShape {
        match shape {
            Shape::Content => CoreShape::Content,
            Shape::Unknown => CoreShape::Unknown,
            stated => CoreShape::stated(stated),
        }
    }
}

impl StatedShape for Shape {
    fn step(&self, step: &str) -> Option<CoreShape> {
        self.after(step).map(CoreShape::from)
    }

    fn items(&self) -> Option<CoreShape> {
        self.item().map(CoreShape::from)
    }
}

/// Mirrors [`ExtraPlaceholder`](flm_core::lang::rewrites::userdefs::template::ExtraPlaceholder):
/// a name of a template whose values the extension computes. What differs: the
/// shape is the extension API's. Across a binding: `{ name, substitution?,
/// shape? }`, where a field left out is `false` and `"content"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ExtraPlaceholder {
    /// The name, as written between the braces of `#{name}`.
    pub name: String,
    /// Whether the name accepts a substitution argument (`#[…]{name}`).
    pub substitution: bool,
    /// What is known of the values of the name.
    pub shape: Shape,
}

impl ExtraPlaceholder {
    /// The mirror of the `flm-core` placeholder `core`, its shape read back with
    /// [`Shape::from_core`].
    pub(crate) fn from_core(core: &CoreExtraPlaceholder) -> ExtraPlaceholder {
        ExtraPlaceholder { name: core.name.clone(), substitution: core.substitution, shape: Shape::from_core(&core.shape) }
    }
}

/// Mirrors [`PlaceholderVocabulary`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary):
/// what a template may refer to, with the [`Shape`] of each argument and of each
/// computed name. What differs: the shapes are the extension API's; `flm-core`'s
/// resolution of a reference has no mirror. Across a binding: `{ arity, names?,
/// shapes?, body?, extras?: [{ name, substitution?, shape? }], accepted? }`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct PlaceholderVocabulary {
    /// The number of declared arguments.
    pub arity: usize,
    /// The declared name of each argument, by index (`None` for an argument
    /// declared without a name).
    pub names: Vec<Option<String>>,
    /// What is known of the values of each argument, by index. An argument past the
    /// end of the list is content.
    pub shapes: Vec<Shape>,
    /// Whether `#{body}` is available (an environment).
    pub body: bool,
    /// The names whose values the extension computes.
    pub extras: Vec<ExtraPlaceholder>,
    /// What a reference may be, as the message about a reference to nothing says
    /// it (`the name of a field of the title page`); `None` for a message that
    /// does not say it.
    pub accepted: Option<String>,
}

impl PlaceholderVocabulary {
    /// Mirrors [`PlaceholderVocabulary::new`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::new):
    /// a vocabulary of `arity` arguments without names, with no body and no
    /// computed names.
    pub fn new(arity: usize) -> PlaceholderVocabulary {
        PlaceholderVocabulary { arity, names: vec![None; arity], ..PlaceholderVocabulary::default() }
    }

    /// Mirrors [`PlaceholderVocabulary::names`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::names()):
    /// sets the argument names, by index.
    pub fn names(mut self, names: Vec<Option<String>>) -> PlaceholderVocabulary {
        self.names = names;
        self
    }

    /// Mirrors [`PlaceholderVocabulary::shapes`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::shapes()):
    /// sets the shapes of the values of the arguments, by index.
    pub fn shapes(mut self, shapes: Vec<Shape>) -> PlaceholderVocabulary {
        self.shapes = shapes;
        self
    }

    /// Mirrors [`PlaceholderVocabulary::with_body`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::with_body):
    /// `#{body}` is available.
    pub fn with_body(mut self) -> PlaceholderVocabulary {
        self.body = true;
        self
    }

    /// Mirrors [`PlaceholderVocabulary::extra`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::extra):
    /// adds a computed name whose values are content; it accepts a substitution
    /// argument when `substitution` is `true`.
    pub fn extra(self, name: impl Into<String>, substitution: bool) -> PlaceholderVocabulary {
        self.extra_with_shape(name, substitution, Shape::Content)
    }

    /// Mirrors [`PlaceholderVocabulary::extra_with_shape`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::extra_with_shape):
    /// adds a computed name, as [`extra`](PlaceholderVocabulary::extra) does,
    /// with the shape `shape`.
    pub fn extra_with_shape(mut self, name: impl Into<String>, substitution: bool, shape: Shape) -> PlaceholderVocabulary {
        self.extras.push(ExtraPlaceholder { name: name.into(), substitution, shape });
        self
    }

    /// Mirrors [`PlaceholderVocabulary::accepting`](flm_core::lang::rewrites::userdefs::PlaceholderVocabulary::accepting):
    /// what a reference may be, as the message about a reference to nothing says
    /// it ([`accepted`](PlaceholderVocabulary#structfield.accepted)).
    pub fn accepting(mut self, accepted: impl Into<String>) -> PlaceholderVocabulary {
        self.accepted = Some(accepted.into());
        self
    }

    /// The `flm-core` vocabulary.
    fn to_core(&self) -> CorePlaceholderVocabulary {
        let extras = self.extras.iter().map(|extra| CoreExtraPlaceholder {
            name: extra.name.clone(),
            substitution: extra.substitution,
            shape: extra.shape.clone().into(),
        });
        CorePlaceholderVocabulary {
            arity: self.arity,
            names: self.names.clone(),
            shapes: self.shapes.iter().cloned().map(Into::into).collect(),
            body: self.body,
            extras: extras.collect(),
            accepted: self.accepted.clone(),
        }
    }
}

/// Mirrors [`TemplateSpec`](flm_core::lang::rewrites::userdefs::TemplateSpec):
/// what to compile, one template text for one parsing mode, against a
/// vocabulary, on behalf of a definition. What differs: the fields are owned
/// (`flm-core`'s borrow them), so that a handler writes the specification as
/// data; the vocabulary is the extension API's; across a binding,
/// `user_definition` and `offset` may be left out (`false`, `0`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TemplateSpec {
    /// The template text.
    pub text: String,
    /// The parsing mode the template is compiled for.
    pub mode: Mode,
    /// What the template may refer to.
    pub vocabulary: PlaceholderVocabulary,
    /// The definition's name as an author writes it (`\foo`), or what the
    /// template is (`the heading title of myhead`), for diagnostics.
    pub definition: String,
    /// The description of the sources created for each use.
    pub label: String,
    /// What the compiled source is called, without the mode.
    pub origin_label: String,
    /// Whether the text is a user definition's own (its compiled source's
    /// origin is then a definition's rather than synthetic).
    pub user_definition: bool,
    /// The definition's argument number offset: `#1` is the argument at this
    /// index.
    pub offset: usize,
}

impl TemplateSpec {
    /// What `f` answers for the `flm-core` specification, which borrows this one.
    pub(crate) fn with_core<R>(&self, f: impl FnOnce(&CoreTemplateSpec<'_>) -> R) -> R {
        let vocabulary = self.vocabulary.to_core();
        f(&CoreTemplateSpec {
            text: &self.text,
            mode: self.mode,
            vocabulary: &vocabulary,
            offset: self.offset,
            definition: &self.definition,
            label: &self.label,
            origin_label: &self.origin_label,
            user_definition: self.user_definition,
        })
    }
}

/// Mirrors [`TemplateLanguage`](flm_core::lang::rewrites::userdefs::TemplateLanguage):
/// the language template texts are parsed in, built from a registry's
/// language. What differs: a durable handle (its token, [`token`](TemplateLanguage::token),
/// is plain data a handler may keep), naming the one template language of
/// the running handler's feature under the registry in use: the adapter
/// builds it at the first [`new`](TemplateLanguage::new) and answers it again
/// at every later one, from any handler of the feature on any thread. The
/// token is stale under another registry or in another feature's handler
/// ([`ExtError::StaleDurable`] where it is resolved).
#[derive(Clone)]
pub struct TemplateLanguage {
    token: DurableToken,
}

impl TemplateLanguage {
    /// Mirrors [`TemplateLanguage::new`](flm_core::lang::rewrites::userdefs::TemplateLanguage::new):
    /// the template language of `lang`. What differs: built once per feature
    /// per registry and kept by the adapter (the durable table `lang` carries),
    /// answered again at every later call.
    ///
    /// # Errors
    ///
    /// The language does not build: [`ExtError::Core`] of kind
    /// `template_language`, its data the list of the build errors' texts.
    pub fn new(lang: &dyn BuiltLang) -> Result<TemplateLanguage, ExtError> {
        let (token, _) = lang.durable_table(Token::new()).language(lang.core_lang(Token::new()))?;
        Ok(TemplateLanguage { token })
    }

    /// No `flm-core` counterpart: the durable token that names the language.
    pub fn token(&self) -> DurableToken {
        self.token
    }

    /// The language the token `token` names, as a value (no check is made
    /// here: [`compile_template_with`] resolves it against the table of the
    /// call).
    pub(crate) fn from_token(token: DurableToken) -> TemplateLanguage {
        TemplateLanguage { token }
    }
}

impl std::fmt::Debug for TemplateLanguage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("TemplateLanguage").field(&self.token).finish()
    }
}

/// Mirrors [`compile_template_with`](flm_core::lang::rewrites::userdefs::compile_template_with):
/// compiles `spec` against `lang` with the template language `language`.
/// What differs: the template is a durable handle (its façade's
/// [`token`](DurableTemplateFacade::token) is plain data a handler may keep,
/// resolved again in a later call by the method `durable_template` of the
/// façade that lent the call: the builder, a stage's context, the expander,
/// the lowerer, a late-initialization hook's language),
/// kept by the adapter in the durable table of the running handler's feature
/// and deduplicated by the specification: a second call with an equal
/// specification, from any handler of the feature on any thread, answers the
/// same template without compiling again. `language` must be the feature's
/// own ([`TemplateLanguage::new`] of a language of the same call's feature).
///
/// # Errors
///
/// `language` is not the template language of the running handler's feature
/// under the registry in use ([`ExtError::StaleDurable`]); the language does
/// not build (as [`TemplateLanguage::new`]); the template does not compile:
/// [`ExtError::Core`] of kind `compile_template`, its detail the
/// compilation's diagnostics' texts joined by `; ` and its data the list of
/// those texts.
pub fn compile_template_with(
    spec: &TemplateSpec,
    lang: &dyn BuiltLang,
    language: &TemplateLanguage,
) -> Result<DurableTemplateFacade, ExtError> {
    let table = lang.durable_table(Token::new());
    table.template_language(language.token)?;
    let (token, _) = table.template(spec, lang.core_lang(Token::new()))?;
    table.compiled_template(token)
}

/// No `flm-core` counterpart: the façades a Rust handler resolves a kept
/// durable token through (the builder, a stage's context, the expander, the
/// lowerer, a late-initialization hook's language), with the method
/// `durable_template`; the trait is sealed (only the adapter implements it).
pub use crate::sealed::DurableOwner;

/// Mirrors [`TemplateValue`](flm_core::lang::rewrites::userdefs::TemplateValue):
/// what a reference of a template stands for in one use of the template, what a
/// placeholder function ([`PlaceholderFunction`]) receives, and what it returns. What
/// differs: content is a list of nodes, which may belong to several trees, where
/// `flm-core` holds a tree. Data converts into a value ([`From`]), as in `flm-core`:
/// `null` is the absent value, a string is a text.
///
/// Across a binding, a value is ordinary data: `null`, a truth value, a number, a
/// text, a list or a map of values; and content, also inside a list or a map. A
/// script receives content as a `Nodes`, and gives content as a `Nodes` or as a `Node`,
/// which is the content of this one node. An array of a script is always a list, and each
/// of its items a value: an array of nodes is a list of contents, and an empty array is
/// the empty list. A template can test a list, loop over it, and give it to an argument that is a
/// list (`\ref{#[f]{a}}`), but cannot write it as a whole (`flm.userdefs.unwritable-value`).
///
/// A script joins nodes and sequences into one content with `Nodes.from([a, b])`, as a
/// WebAssembly or native extension builds a `Nodes`. For instance, the nodes chosen from
/// content by `[...content].filter(…)` are a list, and `Nodes.from([...content].filter(…))`
/// is one content, which is blank where nothing is chosen.
///
/// Content without a node that a placeholder function returns (an empty `Nodes`, alone
/// or inside a list or a map) stays content when the function received content: a
/// function that receives this value later receives a `Nodes` without a node. Where the
/// function received no content, and in a value given to [`ValueBindings::with_value`] or
/// [`ExtraValues::value`], content without a node is the empty text, which a placeholder
/// function receives as a string.
///
/// A value crosses in one form wherever the interface takes or answers one: the arguments
/// and the answer of a placeholder function, the value given to
/// [`ValueBindings::with_value`] or [`ExtraValues::value`], and the values of
/// [`ArgumentValues`]. A number need not be an integer (`6.5`), and a map can hold any key
/// (`$x`, `@handle`).
#[derive(Default)]
pub enum TemplateValue<'t> {
    /// No value: a missing key, or `null` in data.
    #[default]
    Absent,
    /// FLM content: the nodes, in order.
    Content(Vec<Box<dyn Node<'t> + 't>>),
    /// A truth value.
    Bool(bool),
    /// A number.
    Number(serde_json::Number),
    /// A text: characters, which are never parsed as markup.
    Text(String),
    /// A list of values.
    List(Vec<TemplateValue<'t>>),
    /// A map: each key once, with its value, in the order of the data.
    Map(Vec<(String, TemplateValue<'t>)>),
}

impl TemplateValue<'_> {
    /// The `flm-core` value. Content is copied into a tree of its own, each node as it
    /// is, with its place in the source. Content without a node, also inside a list or a
    /// map, is an empty tree at the place `anchor`; without an `anchor`, it is the empty
    /// text.
    ///
    /// # Errors
    ///
    /// Content nests too deeply, or a worker thread for the copy cannot be created:
    /// [`ExtError::Core`] of kind `copy`.
    pub(crate) fn into_core(self, anchor: Option<NodeRef<'_, Flm>>) -> Result<CoreTemplateValue, ExtError> {
        Ok(match self {
            TemplateValue::Absent => CoreTemplateValue::Absent,
            TemplateValue::Content(nodes) => content_to_core(&nodes, anchor)?,
            TemplateValue::Bool(value) => CoreTemplateValue::Bool(value),
            TemplateValue::Number(number) => CoreTemplateValue::Number(number),
            TemplateValue::Text(text) => CoreTemplateValue::Text(text),
            TemplateValue::List(items) => {
                CoreTemplateValue::List(items.into_iter().map(|item| item.into_core(anchor)).collect::<Result<_, _>>()?)
            }
            TemplateValue::Map(entries) => {
                let entries = entries.into_iter().map(|(key, value)| Ok((key, value.into_core(anchor)?)));
                CoreTemplateValue::Map(entries.collect::<Result<_, ExtError>>()?)
            }
        })
    }

    /// The mirror of the `flm-core` value `value`; its nodes share the trees of the
    /// content.
    pub(crate) fn from_core(value: &CoreTemplateValue) -> Self {
        match value {
            CoreTemplateValue::Absent => TemplateValue::Absent,
            CoreTemplateValue::Content(tree) => {
                let nodes = tree.root().children().iter().map(|node| -> Box<dyn Node<'_> + '_> {
                    Box::new(NodeFacade::shared(Arc::clone(tree), node.id()))
                });
                TemplateValue::Content(nodes.collect())
            }
            CoreTemplateValue::Bool(value) => TemplateValue::Bool(*value),
            CoreTemplateValue::Number(number) => TemplateValue::Number(number.clone()),
            CoreTemplateValue::Text(text) => TemplateValue::Text(text.clone()),
            CoreTemplateValue::List(items) => TemplateValue::List(items.iter().map(TemplateValue::from_core).collect()),
            CoreTemplateValue::Map(entries) => {
                TemplateValue::Map(entries.iter().map(|(key, value)| (key.clone(), TemplateValue::from_core(value))).collect())
            }
        }
    }
}

/// The tree of the first content among `values`: the values in order, and the items of a
/// list and the entries of a map in their order, depth first.
pub(crate) fn first_content(values: &[CoreTemplateValue]) -> Option<&NodeTree<Flm>> {
    values.iter().find_map(|value| match value {
        CoreTemplateValue::Content(tree) => Some(&**tree),
        CoreTemplateValue::List(items) => first_content(items),
        CoreTemplateValue::Map(entries) => entries.iter().find_map(|(_, value)| first_content(std::slice::from_ref(value))),
        _ => None,
    })
}

/// The `flm-core` value of the content `nodes`, or of content without a node at
/// `anchor` ([`TemplateValue::into_core`]).
fn content_to_core(nodes: &[Box<dyn Node<'_> + '_>], anchor: Option<NodeRef<'_, Flm>>) -> Result<CoreTemplateValue, ExtError> {
    let nodes: Vec<_> = nodes.iter().map(|node| node.core_node_ref(Token::new())).collect();
    let Some(anchor) = nodes.first().copied().or(anchor) else { return Ok(CoreTemplateValue::Text(String::new())) };
    let failed = |detail| ExtError::Core { kind: "copy".to_string(), detail, data: serde_json::Value::Null };
    on_worker_thread(|| copy_run_into_value(&nodes, &anchor, ValueContent::Own, GuardPolicy::StackBudget))
        .map_err(|error| failed(error.to_string()))?
        .map(CoreTemplateValue::Content)
        .map_err(|error| failed(error.to_string()))
}

impl From<serde_json::Value> for TemplateValue<'_> {
    fn from(data: serde_json::Value) -> Self {
        match data {
            serde_json::Value::Null => TemplateValue::Absent,
            serde_json::Value::Bool(value) => TemplateValue::Bool(value),
            serde_json::Value::Number(number) => TemplateValue::Number(number),
            serde_json::Value::String(text) => TemplateValue::Text(text),
            serde_json::Value::Array(items) => TemplateValue::List(items.into_iter().map(TemplateValue::from).collect()),
            serde_json::Value::Object(entries) => {
                TemplateValue::Map(entries.into_iter().map(|(key, value)| (key, value.into())).collect())
            }
        }
    }
}

impl Clone for TemplateValue<'_> {
    fn clone(&self) -> Self {
        match self {
            TemplateValue::Absent => TemplateValue::Absent,
            TemplateValue::Content(nodes) => {
                TemplateValue::Content(nodes.iter().map(|node| node.clone_box(Token::new())).collect())
            }
            TemplateValue::Bool(value) => TemplateValue::Bool(*value),
            TemplateValue::Number(number) => TemplateValue::Number(number.clone()),
            TemplateValue::Text(text) => TemplateValue::Text(text.clone()),
            TemplateValue::List(items) => TemplateValue::List(items.clone()),
            TemplateValue::Map(entries) => TemplateValue::Map(entries.clone()),
        }
    }
}

impl fmt::Debug for TemplateValue<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TemplateValue::Absent => f.write_str("Absent"),
            TemplateValue::Content(_) => f.write_str("Content"),
            TemplateValue::Bool(value) => f.debug_tuple("Bool").field(value).finish(),
            TemplateValue::Number(number) => f.debug_tuple("Number").field(number).finish(),
            TemplateValue::Text(text) => f.debug_tuple("Text").field(text).finish(),
            TemplateValue::List(items) => f.debug_tuple("List").field(items).finish(),
            TemplateValue::Map(entries) => f.debug_tuple("Map").field(entries).finish(),
        }
    }
}

/// Mirrors [`ArgumentValue`](flm_core::lang::rewrites::userdefs::ArgumentValue): the value
/// of one argument in a use of a definition ([`ArgumentValues`]). Across a binding: `{ name,
/// number, value }`, the name and the number each `null` where there is none.
#[derive(Debug, Clone)]
pub struct ArgumentValue<'t> {
    /// The declared name of the argument (`given` for `#{given}`), if it has one.
    pub name: Option<String>,
    /// The number that a template writes for the argument (`1` for `#1`), under the
    /// definition's argument number offset; `None` for an argument before the offset, which no
    /// number refers to.
    pub number: Option<usize>,
    /// The value: for an argument that the use writes, content, or a list of content for a
    /// comma-separated argument, or a map for a key-value argument (a key without `=` is
    /// `true` in it); the value of the default for one that the use leaves out; the absent
    /// value for one that the use leaves out and that has no default.
    pub value: TemplateValue<'t>,
}

/// Mirrors [`ArgumentValues`](flm_core::lang::rewrites::userdefs::ArgumentValues): the
/// values that one use of a definition gives to its arguments and its body
/// ([`Expander::argument_values`]). Across a binding: `{ arguments, body }`.
#[derive(Debug, Clone)]
pub struct ArgumentValues<'t> {
    /// The value of each declared argument, in the order of the declaration.
    pub arguments: Vec<ArgumentValue<'t>>,
    /// The value of the body: content in a use of an environment, and the absent value in a
    /// use of any other kind of definition.
    pub body: TemplateValue<'t>,
}

impl ArgumentValues<'_> {
    /// The mirror of the `flm-core` values `values`.
    pub(crate) fn from_core(values: CoreArgumentValues) -> Self {
        let arguments = values.arguments.into_iter().map(|argument| ArgumentValue {
            name: argument.name,
            number: argument.number,
            value: TemplateValue::from_core(&argument.value),
        });
        ArgumentValues { arguments: arguments.collect(), body: TemplateValue::from_core(&values.body) }
    }
}

/// Mirrors the function that
/// [`FeatureBuilder::placeholder_function`](flm_core::core::registry::FeatureBuilder::placeholder_function)
/// takes: what a placeholder `#[f]{a, b}` of a template calls. A feature registers it
/// under a name
/// ([`FeatureBuilder::placeholder_function`](crate::api::core::registry::FeatureBuilder::placeholder_function)).
/// What differs: a trait, whose method fails with an [`ExtError`].
///
/// In a script, it is a function, `(given, family) => …`, called with the values as
/// positional parameters, in the order in which the template writes their references:
/// `null` for the absent value, and content as a `Nodes`, which the function reads with
/// [`chars_text`](crate::api::lang::text::chars_text) and with the methods of
/// [`Node`]. A script that answers `undefined` answers the absent value.
pub trait PlaceholderFunction: Send + Sync {
    /// The value of the placeholder for the values `values` of its references, in the
    /// order written, the absent value for a reference that has none. Content in the
    /// answer is made of nodes received in `values`: whole, a part of them, or nodes of
    /// several values in one list. The function creates no markup.
    ///
    /// # Errors
    ///
    /// The function has no answer for these values. An answer that is no
    /// [`TemplateValue`] counts as a failure too. In a user definition or a piece of the
    /// metadata, `flm.userdefs.placeholder-function-failed` is reported with the text of
    /// the error; the section [Failure](flm_core::lang::rewrites::userdefs::function#failure)
    /// of `flm-core` states what happens in every other template.
    fn call<'c>(&self, values: &[TemplateValue<'c>]) -> Result<TemplateValue<'c>, ExtError>;
}

/// Mirrors [`ValueBindings`](flm_core::lang::rewrites::userdefs::ValueBindings):
/// placeholder bindings that give each extra placeholder (`#{name}`) of a
/// template its value, by name: the content of a finished tree, or a value of any
/// type. What differs: built with [`new`](ValueBindings::new),
/// [`with`](ValueBindings::with), which takes a tree as its façade (a number
/// segment's content, a tree [`instantiate`] answered), and
/// [`with_value`](ValueBindings::with_value), which takes content as nodes.
#[derive(Debug, Clone, Default)]
pub struct ValueBindings {
    core: CoreValueBindings,
}

impl ValueBindings {
    /// Mirrors [`ValueBindings::new`](flm_core::lang::rewrites::userdefs::ValueBindings::new):
    /// bindings that hold no value.
    pub fn new() -> ValueBindings {
        ValueBindings::default()
    }

    /// Mirrors [`ValueBindings::with`](flm_core::lang::rewrites::userdefs::ValueBindings::with):
    /// gives the extra placeholder `name` the tree `tree`. What differs: the
    /// tree is its façade, and the bindings share the tree it holds.
    pub fn with(self, name: &str, tree: &dyn Tree) -> ValueBindings {
        ValueBindings { core: self.core.with(name, tree.shared(Token::new())) }
    }

    /// Mirrors [`ValueBindings::with_value`](flm_core::lang::rewrites::userdefs::ValueBindings::with_value):
    /// gives the extra placeholder `name` the value `value`, below which a
    /// reference may write a path (`#{author.0.name}`); a loop `\Foreach` of the
    /// template writes its body for each item of a list. What differs: the value is
    /// the extension API's [`TemplateValue`]; the nodes of its content are copied, and
    /// content without a node is the empty text.
    ///
    /// # Errors
    ///
    /// Content nests too deeply to be copied: [`ExtError::Core`] of kind `copy`.
    pub fn with_value(self, name: &str, value: TemplateValue<'_>) -> Result<ValueBindings, ExtError> {
        Ok(ValueBindings { core: self.core.with_value(name, value.into_core(None)?) })
    }
}

impl PlaceholderBindingsCore for ValueBindings {
    fn with_core(&self, _: Token, f: &mut dyn FnMut(&dyn CorePlaceholderBindings)) {
        f(&self.core);
    }

    fn clone_box<'a>(&self, _: Token) -> Box<dyn PlaceholderBindings + 'a>
    where
        Self: 'a,
    {
        Box::new(self.clone())
    }
}

impl PlaceholderBindings for ValueBindings {}

/// Mirrors [`ExtraValues`](flm_core::lang::rewrites::userdefs::ExtraValues):
/// the values an expansion hook computed for the extra placeholders of a
/// template, each held under the placeholder's name and the text of its
/// substitution argument ([`PlaceholderRef::substitution`]); a pair given
/// twice keeps the later value. What differs: a compiled template is given
/// by its façade (a definition's template or default value,
/// [`ModeVariant::template`], [`ModeVariant::defaults`], or a durable
/// template, [`compile_template_with`]) and held as the `flm-core` template
/// the façade shares; a tree is given by its façade and held as the
/// `flm-core` tree the façade shares; the nodes of the content in a value are copied.
/// Across a binding: a list of `{ name,
/// substitution, value }` in the order given, the substitution a text or
/// `null`, the value `{"template": <handle or durable token>}`, `{"tree":
/// <tree>}`, `{"value": <the data form of a TemplateValue>}` or `"no-value"`.
#[derive(Default)]
pub struct ExtraValues {
    /// The values, in the order given: the name, the substitution text, the
    /// value.
    entries: Vec<(String, Option<String>, ExtraValue)>,
}

/// One value of [`ExtraValues`].
enum ExtraValue {
    /// A compiled template, instantiated in place.
    Template(Arc<CoreCompiledTemplate>),
    /// A tree, whose root's children are substituted.
    Tree(Arc<NodeTree<Flm>>),
    /// A value of any type.
    Value(CoreTemplateValue),
    /// No value.
    NoValue,
}

impl ExtraValues {
    /// Mirrors [`ExtraValues::new`](flm_core::lang::rewrites::userdefs::ExtraValues::new):
    /// values that hold nothing.
    pub fn new() -> ExtraValues {
        ExtraValues::default()
    }

    /// Mirrors [`ExtraValues::template`](flm_core::lang::rewrites::userdefs::ExtraValues::template):
    /// gives the extra placeholder `name`, written with the substitution
    /// argument whose text is `substitution` (`None` for a placeholder
    /// written without one), the compiled template `template`, instantiated
    /// in place. What differs: `template` is a façade, a definition's
    /// template or default value or a durable template; the values hold the
    /// `flm-core` template it shares.
    pub fn template(self, name: &str, substitution: Option<&str>, template: &dyn CompiledTemplate) -> ExtraValues {
        self.push(name, substitution, ExtraValue::Template(template.shared(Token::new())))
    }

    /// Mirrors [`ExtraValues::tree`](flm_core::lang::rewrites::userdefs::ExtraValues::tree):
    /// gives the extra placeholder `name`, written with the substitution
    /// argument whose text is `substitution`, the tree `tree`, whose root's
    /// children are substituted. What differs: the tree is its façade; the
    /// values hold the `flm-core` tree it shares.
    pub fn tree(self, name: &str, substitution: Option<&str>, tree: &dyn Tree) -> ExtraValues {
        self.push(name, substitution, ExtraValue::Tree(tree.shared(Token::new())))
    }

    /// Mirrors [`ExtraValues::value`](flm_core::lang::rewrites::userdefs::ExtraValues::value):
    /// gives the extra placeholder `name`, written with the substitution
    /// argument whose text is `substitution`, the value `value`, below which a
    /// reference may write a path (`#{result.0.name}`) and which a loop `\Foreach` and a
    /// placeholder function read. What differs: the value is the extension API's
    /// [`TemplateValue`]; the nodes of its content are copied, and content without a node is
    /// the empty text.
    ///
    /// The definition declares the name with the shape of its values
    /// ([`Definition::extra_placeholder_with_shape`], `Shape::Unknown.into()` where nothing is
    /// known of them): below a name of the shape [`Content`](Shape::Content), a path and a loop
    /// do not compile.
    ///
    /// # Errors
    ///
    /// Content nests too deeply to be copied: [`ExtError::Core`] of kind `copy`.
    pub fn value(self, name: &str, substitution: Option<&str>, value: TemplateValue<'_>) -> Result<ExtraValues, ExtError> {
        let value = value.into_core(None)?;
        Ok(self.push(name, substitution, ExtraValue::Value(value)))
    }

    /// Mirrors [`ExtraValues::no_value`](flm_core::lang::rewrites::userdefs::ExtraValues::no_value):
    /// gives the extra placeholder `name`, written with the substitution
    /// argument whose text is `substitution`, no value.
    pub fn no_value(self, name: &str, substitution: Option<&str>) -> ExtraValues {
        self.push(name, substitution, ExtraValue::NoValue)
    }

    /// Mirrors [`ExtraValues::over`](flm_core::lang::rewrites::userdefs::ExtraValues::over):
    /// the bindings that answer an extra placeholder from these values, as
    /// [`Unresolvable`](flm_core::lang::rewrites::userdefs::PlaceholderValue::Unresolvable)
    /// when they hold none for its name and substitution text, and every
    /// other placeholder from `base`. What differs: the bindings are a façade
    /// that owns a copy of `base` and `flm-core`'s values, so that it lends
    /// them borrowed for the whole instantiation, as `flm-core`'s bindings do;
    /// it borrows nothing of these values.
    pub fn over<'b>(&self, base: &(dyn PlaceholderBindings + 'b)) -> Box<dyn PlaceholderBindings + 'b> {
        let mut values = CoreExtraValues::new();
        for (name, substitution, value) in &self.entries {
            let substitution = substitution.as_deref();
            values = match value {
                ExtraValue::Template(template) => values.template(name, substitution, Arc::clone(template)),
                ExtraValue::Tree(tree) => values.tree(name, substitution, Arc::clone(tree)),
                ExtraValue::Value(value) => values.value(name, substitution, value.clone()),
                ExtraValue::NoValue => values.no_value(name, substitution),
            };
        }
        Box::new(LayeredBindingsFacade::new(values, base.clone_box(Token::new())))
    }

    /// Appends `value` under `name` and `substitution`.
    fn push(mut self, name: &str, substitution: Option<&str>, value: ExtraValue) -> ExtraValues {
        self.entries.push((name.to_string(), substitution.map(str::to_string), value));
        self
    }
}

impl fmt::Debug for ExtraValues {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let entries = self.entries.iter().map(|(name, substitution, value)| {
            let value = match value {
                ExtraValue::Template(template) => format!("template {:?}", template.text()),
                ExtraValue::Tree(_) => "tree".to_string(),
                ExtraValue::Value(value) => format!("value {value:?}"),
                ExtraValue::NoValue => "no value".to_string(),
            };
            (name, substitution, value)
        });
        f.debug_list().entries(entries).finish()
    }
}

/// Mirrors [`instantiate`](fn@flm_core::lang::rewrites::userdefs::instantiate):
/// instantiates `template` under `bindings` as a new tree, attributed to the
/// span of `site`. What differs: the template is a façade (a durable one,
/// [`compile_template_with`], or a definition's variant's template or default
/// value, [`ModeVariant::template`], [`ModeVariant::defaults`]), the bindings
/// a façade ([`ValueBindings`], [`DefinitionBindings::new`] or
/// [`ExtraValues::over`]); the guard policy is
/// [`GuardPolicy::StackBudget`]; the new tree is a façade, which a rule
/// splices ([`Lowerer::splice`](crate::api::core::lowering::Lowerer::splice)).
///
/// As `flm-core`'s, the call must run on a [worker
/// thread](flm_core::lang::guard#the-worker-thread-requirement), since the
/// instantiation descends the template recursively; it calls `flm-core`'s
/// function in place and does not move to one. The calls that are lent a
/// node to instantiate at (a lowering rule's body, an expansion hook, a
/// stage) run on the library's worker threads already, so a handler needs
/// nothing more; a caller of its own outside them wraps the call in
/// [`on_worker_thread`].
///
/// # Errors
///
/// The instantiation fails (a placeholder the bindings cannot give a value,
/// the content nesting too deeply), or reports a problem at the site (a list or
/// a map that cannot be written, a text or a truth value inside a formula in a
/// language that states no command for it, a placeholder function that fails,
/// content or a text that `\IfBoolean…` tests and that is not a truth value):
/// [`ExtError::Core`] of kind `expand`.
pub fn instantiate(
    site: &dyn Node<'_>,
    template: &dyn CompiledTemplate,
    bindings: &dyn PlaceholderBindings,
) -> Result<Box<dyn Tree>, ExtError> {
    let span = site.core_node_ref(Token::new()).span().clone();
    let mut answer = None;
    let mut diags = FlmDiagnostics::new();
    template.with_core(Token::new(), &mut |template| {
        bindings.with_core(Token::new(), &mut |bindings| {
            answer = Some(core_instantiate(&span, template, bindings, GuardPolicy::StackBudget, &mut diags));
        });
    });
    let failed = |detail| ExtError::Core { kind: "expand".to_string(), detail, data: serde_json::Value::Null };
    match answer {
        // `None` only for the bindings of a definition with no compiled
        // variant for its mode, which `variant_for_use` never answers.
        None => Err(ExtError::Argument {
            method: String::new(),
            detail: "the bindings must come from a definition compiled for the mode of the use".to_string(),
        }),
        Some(Err(error)) => Err(failed(error.to_string())),
        Some(Ok(tree)) => match diags.iter().next() {
            Some(diagnostic) => Err(failed(diagnostic.message())),
            None => Ok(Box::new(TreeFacade::new(Arc::new(tree)))),
        },
    }
}

fn _object_safe(
    _: &dyn Expand,
    _: &dyn Expander,
    _: &dyn ExpandCx,
    _: &dyn ModeVariant,
    _: &dyn CompiledTemplate,
    _: &dyn PlaceholderBindings,
    _: &dyn PlaceholderFunction,
) {
}
