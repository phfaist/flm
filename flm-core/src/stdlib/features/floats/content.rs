//! Content handlers: what decides which content a float type accepts.
//!
//! A **content handler** ([`FloatContentHandler`]) is a value with a name that
//! accepts a float's content or refuses it. A float type lists, by name, the
//! content handlers it accepts ([`FloatType::handlers`](super::FloatType::handlers));
//! the float's rule tries them in that order, and the first that accepts the
//! content decides. Content that no handler of the type accepts is reported
//! ([`ContentRefused`](super::ContentRefused)).
//!
//! Content handlers are contributed to the service slot [`CONTENT_SLOT`]
//! (`flm.floats.content`) by the feature that owns the kind of content a
//! handler accepts: the `graphics` feature contributes `includegraphics`,
//! which accepts exactly one image, and the `cells` feature contributes
//! `cells`, which accepts exactly one table of cells. The `floats` feature
//! contributes only `any` ([`AnyContent`]), which accepts any content. A
//! feature contributes its handler as a peer contribution
//! ([`peer_slot`](crate::core::registry::FeatureBuilder::peer_slot)): the
//! registry build drops it with one Note when the `floats` feature is not
//! registered, so the contributing feature builds with or without floats.
//!
//! ```
//! use std::sync::Arc;
//! use flm_core::core::registry::{BuildError, FeatureBuilder, FeatureInfo, FlmFeature};
//! use flm_core::lang::Flm;
//! use flm_core::stdlib::features::floats::{CONTENT_SLOT, FloatContentHandler};
//! use techy::core::node::NodeRef;
//!
//! /// Admits exactly one paragraph.
//! struct OneParagraph;
//!
//! impl FloatContentHandler for OneParagraph {
//!     fn name(&self) -> &str {
//!         "one-paragraph"
//!     }
//!     fn admit(&self, content: &[NodeRef<'_, Flm>]) -> Result<(), String> {
//!         match content {
//!             [one] if one.group_type() == Some(flm_core::lang::FlmGroupType::Paragraph) => Ok(()),
//!             _ => Err("exactly one paragraph".to_string()),
//!         }
//!     }
//! }
//!
//! struct Mine;
//! impl FlmFeature for Mine {
//!     fn info(&self) -> FeatureInfo { FeatureInfo::new("mine", "Mine") }
//!     fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
//!         b.peer_slot::<dyn FloatContentHandler>(CONTENT_SLOT, Arc::new(OneParagraph))
//!     }
//! }
//! ```
//!
//! # Content properties
//!
//! A handler that accepted a float's content may also report what it knows
//! about that content: its **content properties** ([`ContentProperties`]),
//! which a float's rule may use without knowing the kind of content. The
//! properties of a float are those that the first handler of its type's list
//! that accepts its content gives ([`Handlers::content_properties`]). One
//! property is defined, the **shown width** of the content
//! ([`ContentProperties::shown_width`]): `includegraphics` gives the width
//! at which its image is shown, where that width is known as a physical
//! length; `cells` and `any` give no property.
//!
//! A handler gives its properties with
//! [`content_properties`](FloatContentHandler::content_properties), which may
//! read the run's tables and options, and names what it reads with
//! [`content_properties_reads`](FloatContentHandler::content_properties_reads).
//! Both have default implementations, which give no property and read
//! nothing. A float's rule that asks for content properties is declared
//! once every handler is known, in the second round of the registry build,
//! with every handler's reads merged into its declaration
//! ([`ContentPropertiesReads::declare_in`]): the rule of the recomposed LaTeX
//! ([`latex`](super::latex)) is one, which writes a float whose shown width
//! is greater than the render option `float_starred_past_width` in the
//! starred environment of its type.
//!
//! When the registry is built, the feature's build hook reads every
//! contribution of the slot into a [`Handlers`] value that the feature's
//! lowering rules share. The stage [`CHECK_HANDLERS`]
//! (`flm.floats.check-handlers`) reports, once per run, each handler that a
//! float type used in the document lists and that no registered feature
//! contributes ([`MissingHandler`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use techy::core::node::NodeRef;
use techy::error::Diagnostic;

use crate::core::data::store::StageOut;
use crate::core::data::table::{TableKey, TableRef};
use crate::core::lowering::{LowerError, Lowerer, LoweringDecl};
use crate::core::plan::PlanCx;
use crate::core::registry::{BuildError, FeatureBuilder, Finalizer};
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::lang::{Flm, FlmOrigin, nowhere};
use crate::model::options::{OptionRef, Options};
use crate::stdlib::backends::pres::PhysicalLength;
use crate::stdlib::features::index::{ELEMENT_INDEX, walk_values_of};

use super::config::FloatType;
use super::diagnostics::{MissingHandler, StageFailed};
use super::elements::FloatElement;
use super::{ANY_HANDLER, CHECK_HANDLERS, CONTENT_SLOT, TYPES_SLOT};

/// A **content handler**: a value that accepts a float's content or refuses
/// it, contributed to the service slot [`CONTENT_SLOT`] and listed by name by
/// the float types that accept it. See the [module documentation](self).
///
/// The registry build fails when two contributed handlers have the same
/// name.
pub trait FloatContentHandler: Send + Sync {
    /// Returns the handler's name, by which a float type lists it
    /// ([`FloatType::handlers`](super::FloatType::handlers)): `any`,
    /// `includegraphics`, `cells`. Unique among the slot's contributions.
    fn name(&self) -> &str;

    /// Returns `Ok(())` when the handler accepts `content`, the float's
    /// content nodes in order: the direct children of its body and the
    /// paragraphs built there, without the commands `\caption`, `\label` and
    /// `\nonumber`, whitespace and source comments
    /// ([`float_body`](super::float_body)). A paragraph holding one of those
    /// commands beside other content is one content node; the float's rule
    /// leaves the command out when it lowers the paragraph. On the raw tree
    /// that the recomposed LaTeX reads (the frozen tree that the
    /// block-structure pass has not processed; [the raw
    /// tree](mod@crate::stdlib::backends::latex_recomposed::rules#the-raw-tree)),
    /// where no paragraph is built, the
    /// content nodes are the body's direct children without the paragraph
    /// breaks. A handler that counts blocks (one image, one table) therefore
    /// gives the same result on both trees.
    ///
    /// # Errors
    ///
    /// The refusal: a description of what the handler accepts, which
    /// completes the sentence "a ‘figure’ must hold …", for example `exactly
    /// one image`. The float's rule reports the refusals only where no
    /// handler of the type accepts the content.
    fn admit(&self, content: &[NodeRef<'_, Flm>]) -> Result<(), String>;

    /// Returns the [content properties](ContentProperties) of `content`, the
    /// float's content nodes as [`admit`](FloatContentHandler::admit) reads
    /// them, which this handler accepted. The default returns no property.
    ///
    /// `lw` is the lowering context of the float's rule: it gives the
    /// backend's name ([`Lowerer::backend`]), the address of a node
    /// ([`Lowerer::addr_of`]), and read access to the run's tables and
    /// options through `get` and `option`, defined on `dyn Lowerer`. The rule
    /// declares every table and option that a contributed handler names in
    /// [`content_properties_reads`](FloatContentHandler::content_properties_reads),
    /// so a handler reads only those.
    ///
    /// # Errors
    ///
    /// A [`LowerError`] where a read fails or `content` is not of the
    /// structure the handler accepted; the float's rule then fails as for
    /// any error of its own.
    fn content_properties(
        &self,
        content: &[NodeRef<'_, Flm>],
        lw: &dyn Lowerer,
    ) -> Result<ContentProperties, LowerError> {
        let _ = (content, lw);
        Ok(ContentProperties::default())
    }

    /// Returns the tables and options that
    /// [`content_properties`](FloatContentHandler::content_properties) reads.
    /// The default is none.
    fn content_properties_reads(&self) -> ContentPropertiesReads {
        ContentPropertiesReads::new()
    }
}

/// The **content properties** of a float: what is known about its content
/// that a float's rule may use without knowing the kind of content, each
/// property `None` where it is not known.
///
/// The content handler of a float's type that accepts its content gives
/// them ([`FloatContentHandler::content_properties`];
/// [`Handlers::content_properties`]). A property is measured, computed, or
/// written by the author (the width given to an image, for instance); the
/// struct is non-exhaustive, so that further properties can join it.
///
/// # Examples
///
/// ```
/// use flm_core::stdlib::backends::pres::{Length, PhysicalLength};
/// use flm_core::stdlib::features::floats::ContentProperties;
///
/// let mut properties = ContentProperties::default();
/// assert_eq!(properties.shown_width, None);
/// properties.shown_width = PhysicalLength::new(Length::parse("5cm")?);
/// assert_eq!(properties.shown_width.map(|width| width.to_string()).as_deref(), Some("5cm"));
/// # Ok::<(), flm_core::stdlib::backends::pres::LengthError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ContentProperties {
    /// The **shown width**: the width at which the content is shown, as a
    /// physical length, where it is known.
    pub shown_width: Option<PhysicalLength>,
}

/// The tables and options that a content handler reads to give the
/// [content properties](ContentProperties) of a float's content
/// ([`FloatContentHandler::content_properties_reads`]).
///
/// A float's rule that asks for content properties merges the reads of every
/// contributed handler into its own declaration
/// ([`declare_in`](ContentPropertiesReads::declare_in)), so that each read a
/// handler makes is a read the rule declares.
#[derive(Debug, Clone, Default)]
pub struct ContentPropertiesReads {
    /// The tables read, which the run must hold
    /// ([`LoweringDecl::reads`]).
    pub reads: Vec<TableRef>,
    /// The tables read where the run holds them
    /// ([`LoweringDecl::reads_opt`]).
    pub reads_opt: Vec<TableRef>,
    /// The option types read ([`LoweringDecl::option`]).
    pub options: Vec<OptionRef>,
}

impl ContentPropertiesReads {
    /// Returns no read.
    pub fn new() -> ContentPropertiesReads {
        ContentPropertiesReads::default()
    }

    /// Adds a table read, which the run must hold, and returns the reads.
    pub fn reads(mut self, table: impl TableKey) -> ContentPropertiesReads {
        self.reads.push(table.table_ref());
        self
    }

    /// Adds a table read where the run holds it, and returns the reads.
    pub fn reads_opt(mut self, table: impl TableKey) -> ContentPropertiesReads {
        self.reads_opt.push(table.table_ref());
        self
    }

    /// Adds the option type `T`, and returns the reads.
    pub fn option<T: Options>(mut self) -> ContentPropertiesReads {
        self.options.push(OptionRef::of::<T>());
        self
    }

    /// Returns `decl` with these reads added, each that it does not already
    /// declare. A table read that the run must hold replaces a read of the
    /// same table where the run holds it.
    pub fn declare_in(&self, mut decl: LoweringDecl) -> LoweringDecl {
        for table in &self.reads {
            decl.reads_opt.retain(|declared| declared != table);
            if !decl.reads.contains(table) {
                decl.reads.push(table.clone());
            }
        }
        for table in &self.reads_opt {
            if !decl.reads_opt.contains(table) && !decl.reads.contains(table) {
                decl.reads_opt.push(table.clone());
            }
        }
        for option in &self.options {
            if !decl.options.contains(option) {
                decl.options.push(option.clone());
            }
        }
        decl
    }
}

/// The content handler `any` ([`ANY_HANDLER`]), the only one the `floats`
/// feature contributes: it accepts any content, including no content.
#[derive(Debug, Default, Clone, Copy)]
pub struct AnyContent;

impl FloatContentHandler for AnyContent {
    fn name(&self) -> &str {
        ANY_HANDLER
    }

    fn admit(&self, _content: &[NodeRef<'_, Flm>]) -> Result<(), String> {
        Ok(())
    }
}

/// The content handlers of a registry, by name, as the float's rules read
/// them.
///
/// The feature creates one value when it registers and shares it among its
/// lowering rules (the general rule and the rules of the `html` and
/// `latex-recomposed` backends). The feature's build hook (a
/// [`Finalizer`]) fills it once, when the registry is built, from every
/// contribution to the service slot [`CONTENT_SLOT`]. A value created with
/// [`Default`] and never filled holds no handler.
#[derive(Default)]
pub struct Handlers {
    by_name: OnceLock<BTreeMap<String, Arc<dyn FloatContentHandler>>>,
}

impl std::fmt::Debug for Handlers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let names: Vec<&String> = self.by_name.get().map(|by| by.keys().collect()).unwrap_or_default();
        f.debug_struct("Handlers").field("by_name", &names).finish()
    }
}

/// Which content handler of a float's type accepted the float's content, or
/// the refusals where none did, as [`Handlers::verdict`] returns it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The handler of this name, the first of the type's handlers to accept
    /// the content, accepted it.
    Admitted(String),
    /// No handler of the type accepted the content. The list holds the
    /// refusal of each handler that a registered feature contributes, in the
    /// type's order. A handler that no registered feature contributes has no
    /// entry, so the list is empty where none of the type's handlers is
    /// contributed.
    Refused(Vec<String>),
}

impl Handlers {
    /// Returns the handler of the name `name`, where a registered feature
    /// contributes one.
    pub fn get(&self, name: &str) -> Option<&Arc<dyn FloatContentHandler>> {
        self.by_name.get()?.get(name)
    }

    /// Returns how `content` fares against the handlers `names`, tried in
    /// order: the first that accepts it decides. A name that no registered
    /// feature contributes accepts nothing and adds no refusal to the list,
    /// since the document's author cannot write the content it would
    /// accept.
    pub fn verdict(&self, names: &[String], content: &[NodeRef<'_, Flm>]) -> Verdict {
        let mut refusals = Vec::with_capacity(names.len());
        for name in names {
            if let Some(handler) = self.get(name) {
                match handler.admit(content) {
                    Ok(()) => return Verdict::Admitted(name.clone()),
                    Err(refusal) => refusals.push(refusal),
                }
            }
        }
        Verdict::Refused(refusals)
    }

    /// Returns the [content properties](ContentProperties) of a float's
    /// `content`, given the `verdict` of its type's handlers on it: those
    /// that the handler which accepted it gives
    /// ([`FloatContentHandler::content_properties`]), and no property where
    /// none did.
    ///
    /// # Errors
    ///
    /// The handler's [`LowerError`].
    pub fn content_properties(
        &self,
        verdict: &Verdict,
        content: &[NodeRef<'_, Flm>],
        lw: &dyn Lowerer,
    ) -> Result<ContentProperties, LowerError> {
        match verdict {
            Verdict::Admitted(name) => match self.get(name) {
                Some(handler) => handler.content_properties(content, lw),
                None => Ok(ContentProperties::default()),
            },
            Verdict::Refused(_) => Ok(ContentProperties::default()),
        }
    }
}

/// The feature's build hook: it reads every contribution of the service slot
/// [`CONTENT_SLOT`] into the feature's [`Handlers`], and fails the registry
/// build for two handlers of one name and for two float types of one name in
/// the service slot [`TYPES_SLOT`].
pub(super) struct CollectHandlers {
    pub(super) handlers: Arc<Handlers>,
}

impl Finalizer for CollectHandlers {
    fn finalize(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        let refuse = |b: &FeatureBuilder<'_>, detail: String| BuildError::Feature {
            feature: b.feature().clone(),
            detail,
        };
        let Some(services) = b.services() else {
            return Err(refuse(b, "the content slot must be assembled before the finalizer runs".into()));
        };
        // A type another feature contributed is checked against the others
        // here, once the slot holds them all.
        let mut types = BTreeSet::new();
        for float_type in services.services_named::<FloatType>(TYPES_SLOT) {
            if !types.insert(float_type.name.as_str()) {
                return Err(refuse(
                    b,
                    format!("the float type `{}` may not be declared twice", float_type.name),
                ));
            }
        }
        // The rule keeps the shared values themselves: it has no access to the
        // registry's services while it runs.
        let mut by_name: BTreeMap<String, Arc<dyn FloatContentHandler>> = BTreeMap::new();
        for handler in services.shared_named::<dyn FloatContentHandler>(CONTENT_SLOT) {
            let name = handler.name().to_string();
            if by_name.insert(name.clone(), Arc::clone(handler)).is_some() {
                return Err(refuse(
                    b,
                    format!("the float content handler `{name}` may not be contributed twice"),
                ));
            }
        }
        if self.handlers.by_name.set(by_name).is_err() {
            return Err(refuse(b, "the feature may be registered at most once in a registry".into()));
        }
        Ok(())
    }
}

/// The stage [`CHECK_HANDLERS`]
/// (`flm.floats.check-handlers`): a check that runs once per document and
/// reports, once per run, each content handler that a float type used in the
/// document lists and that no registered feature contributes
/// ([`MissingHandler`], a Note, at the first float of the type). Every rule
/// that lowers a float requires it, so it runs wherever a float may be
/// lowered; it is a member of the collection
/// [`flm.validated`](crate::stdlib::VALIDATED), so the `check` workflow
/// ([`CHECK_WORKFLOW`](crate::stdlib::CHECK_WORKFLOW)), which validates a
/// document and writes no output, runs it too. It finds the floats through
/// the element index ([`ElementIndex`](crate::stdlib::features::index::ElementIndex), table [`ELEMENT_INDEX`]).
pub(super) struct CheckHandlers;

impl Stage for CheckHandlers {
    fn decl(&self) -> StageDecl {
        StageDecl::new(CHECK_HANDLERS, Effect::Check, Scope::Document).provides(CHECK_HANDLERS).docs(
            "Reports, once per run, each content handler that a float type used in the \
             document lists and that no registered feature contributes (a Note, at the first \
             float of the type).",
        )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().reads(ELEMENT_INDEX)
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let index = match cx.get(ELEMENT_INDEX) {
            Ok(Some(index)) => index,
            Ok(None) => return,
            Err(error) => {
                out.diags.push(Diagnostic::error(
                    StageFailed { stage: CHECK_HANDLERS.to_string(), detail: error.to_string() },
                    nowhere(FlmOrigin::none()),
                ));
                return;
            }
        };
        let contributed: BTreeSet<&str> = cx
            .registry()
            .services()
            .services_named::<dyn FloatContentHandler>(CONTENT_SLOT)
            .map(|handler| handler.name())
            .collect();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for (_, node, value) in walk_values_of::<FloatElement>(cx, index) {
            let float_type = &value.float_type;
            if !seen.insert(float_type.name.to_string()) {
                continue;
            }
            for handler in &float_type.handlers {
                if !contributed.contains(handler.as_str()) {
                    out.diags.push(Diagnostic::note(
                        MissingHandler {
                            float_type: float_type.name.to_string(),
                            handler: handler.clone(),
                        },
                        node.span().clone(),
                    ));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_any_handler_admits_everything() {
        assert_eq!(AnyContent.name(), "any");
        assert_eq!(AnyContent.admit(&[]), Ok(()));
    }

    #[test]
    fn a_handler_reads_nothing_by_default_and_its_reads_join_a_declaration_once() {
        use crate::stdlib::backends::latex_recomposed::LatexRecomposedRenderOptions;
        use crate::stdlib::features::numbering::COUNTERS;
        use crate::stdlib::features::refs::ANCHORS;

        let none = AnyContent.content_properties_reads();
        assert!(none.reads.is_empty() && none.reads_opt.is_empty() && none.options.is_empty());
        let reads = ContentPropertiesReads::new()
            .reads(ANCHORS)
            .reads_opt(COUNTERS)
            .option::<LatexRecomposedRenderOptions>();
        let decl = LoweringDecl::new().reads_opt(ANCHORS).option::<LatexRecomposedRenderOptions>();
        let decl = reads.declare_in(reads.declare_in(decl));
        assert_eq!(decl.reads, [ANCHORS.table_ref()]);
        assert_eq!(decl.reads_opt, [COUNTERS.table_ref()]);
        assert_eq!(decl.options.len(), 1);
    }

    #[test]
    fn a_handler_nobody_contributes_admits_nothing() {
        let handlers = Handlers::default();
        let _ = handlers.by_name.set(BTreeMap::from([(
            "any".to_string(),
            Arc::new(AnyContent) as Arc<dyn FloatContentHandler>,
        )]));
        let names = |list: &[&str]| list.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert_eq!(handlers.verdict(&names(&["cells", "any"]), &[]), Verdict::Admitted("any".into()));
        assert_eq!(handlers.verdict(&names(&["cells"]), &[]), Verdict::Refused(Vec::new()));
    }
}
