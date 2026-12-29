//! `ExtExpand`, `flm-core`'s expansion hook over the extension API's
//! [`Expand`], and the façades it lends to the hook: the expander
//! ([`ExpanderFacade`]), the context ([`ExpandCxFacade`]), and the definition
//! façades a hook instantiates its definition's template through
//! (`ModeVariantFacade`, `CompiledTemplateFacade`,
//! `DefinitionBindingsFacade`, `LayeredBindingsFacade`, crate-private).
//!
//! # One call
//!
//! [`ExtExpand::expand`] lends the hook three façades on its own stack: the use
//! site ([`NodeFacade::lent`]), the context and the expander, each over
//! `flm-core`'s own objects for this call. When the hook instantiates a
//! template whose content uses another scripted macro, `flm-core` calls that
//! macro's hook while the outer `instantiate` runs; the inner call is a new
//! [`ExtExpand::expand`] with façades of its own, so the calls nest as the
//! pass's own calls do.
//!
//! # What ends the pass
//!
//! A failure of `flm-core`'s pass met through a façade (a staging failure, a
//! failure inside an instantiated template) reaches the hook as
//! [`ExtError::Core`] of kind `expand`, and the façade keeps the original
//! error: whatever the hook answers then, the pass ends with that error, as
//! it does when a compiled hook propagates it. A hook's own failure (`Err`, or
//! an answer naming nodes this call did not stage) recovers the use site as
//! its literal text with the Error `flm.ext.handler-failed`.
//!
//! A default without a value does not end the pass: when the use site leaves
//! out an argument whose default refers to an extra placeholder,
//! [`Expander::argument_values`] answers [`ExtError::Core`] of kind
//! `flm.userdefs.bad-placeholder`. A hook may catch this error; a hook that
//! propagates it fails, and the use site is recovered as above.
//!
//! # The definition façades
//!
//! A variant owns the definition's `Arc` and the mode, which a use site's
//! bindings copy from it, and the `Arc`s of the template and default values
//! that the `flm-core` variant holds. A template's façade holds one of these
//! `Arc`s, as a durable template's façade holds its template. A use site's
//! bindings own the definition's `Arc`, the mode and a copy of the use site's
//! node, and build `flm-core`'s bindings over the site and the definition's
//! compiled variant for the mode inside their sealed accessor, when
//! [`Expander::instantiate`] asks. A template given to
//! [`ExtraValues`](crate::api::lang::rewrites::userdefs::ExtraValues) is held
//! as the `Arc` its façade shares. The bindings of
//! [`ExtraValues::over`](crate::api::lang::rewrites::userdefs::ExtraValues::over)
//! own `flm-core`'s values, each tree resolved when they are made, and a
//! copy of their base, and lay the values over the base's `flm-core`
//! bindings when asked.

use std::sync::Arc;

use flm_core::lang::rewrites::userdefs::{
    BadPlaceholder, PlaceholderProblem,
    CompiledTemplate as CoreCompiledTemplate, DefinitionBindings as CoreDefinitionBindings, Expand as CoreExpand,
    ExpandCx as CoreExpandCx, ExpandError, ExpandPolicy, Expander as CoreExpander, Expansion as CoreExpansion,
    ExtraValues as CoreExtraValues, ModeVariant as CoreModeVariant, PlaceholderBindings as CorePlaceholderBindings,
    UserDefinition as CoreUserDefinition,
};
use flm_core::lang::{Flm, FlmDiagnostic};
use flm_core::model::element::element_of;
use flm_core::techy::core::node::{BuildId, NodeKind, NodeRef};
use flm_core::techy::core::Lang;
use flm_core::techy::error::DiagnosticInfo;
use flm_core::techy::source::TextContent;

use crate::adapter::diag::ExtCondition;
use crate::adapter::names::Owner;
use crate::adapter::node::NodeFacade;
use crate::adapter::values::{diagnostic_to_core, diagnostic_value_to_json};
use crate::api::lang::mint::Mode;
use crate::api::lang::rewrites::userdefs::{
    ArgumentValues, CompiledTemplate, Expand, ExpandCx, Expander, Expansion, ModeVariant, PlaceholderBindings, PlaceholderRef, Staged,
    UserDefinition,
};
use crate::api::techy::error::Diagnostic;
use crate::api::techy::node::Node;
use crate::runtime::ExtError;
use crate::adapter::builder::BuiltLangFacade;
use crate::adapter::durable::DurableTable;
use crate::api::lang::BuiltLang;
use crate::sealed::{
    CompiledTemplateCore, DurableOwner, ExpandCxCore, ExpanderCore, ModeVariantCore, PlaceholderBindingsCore, Sealed, Token,
};

/// `flm-core`'s expansion hook over an extension's [`Expand`]: what an
/// element's `Expand` aspect holds once the element is registered, with the
/// extension and the package that registered it.
pub struct ExtExpand {
    /// The extension's hook.
    pub(crate) hook: Arc<dyn Expand>,
    /// The extension and the package that registered the hook.
    pub(crate) owner: Owner,
    /// The user definition the element was declared from, when a helper made
    /// the declaration ([`UserDefinition::element_def_with`]); answered by
    /// [`ExpandCx::definition`].
    pub(crate) definition: Option<UserDefinition>,
}

impl CoreExpand for ExtExpand {
    fn policy(&self) -> ExpandPolicy {
        self.hook.policy()
    }

    /// Lends the hook the use site, the context and the expander, and maps
    /// its answer: `Default` and `Emit` as they are; an `Err`, or an `Emit`
    /// naming a node this call did not stage, recovers the use site with the
    /// Error `flm.ext.handler-failed`.
    ///
    /// # Errors
    ///
    /// A failure of the pass met through a façade during the call, or by the
    /// recovery itself ([`ExpandError`]); it ends the pass.
    fn expand(
        &self,
        node: NodeRef<'_, Flm>,
        cx: &mut CoreExpandCx<'_>,
        xp: &mut dyn CoreExpander,
    ) -> Result<CoreExpansion, ExpandError> {
        let site = NodeFacade::lent(node);
        let lent = Lent { cx: address_of(cx), site: node };
        let mut cx_facade =
            ExpandCxFacade { cx, site: node, definition: self.definition.as_ref(), staged: Vec::new(), failure: None };
        let mut xp_facade =
            ExpanderFacade { xp, lent, owner: &self.owner, staged: Vec::new(), failure: None };
        let answer = self.hook.expand(&site, &mut cx_facade, &mut xp_facade);
        if let Some(failure) = cx_facade.failure.take().or_else(|| xp_facade.failure.take()) {
            return Err(failure);
        }
        let answer = answer.and_then(|expansion| match expansion {
            Expansion::Default => Ok(CoreExpansion::Default),
            Expansion::Emit(staged) => {
                let mut minted = cx_facade.staged;
                minted.extend(xp_facade.staged);
                emitted(&staged, &minted).map(CoreExpansion::Emit)
            }
        });
        match answer {
            Ok(expansion) => Ok(expansion),
            Err(error) => {
                let handler = format!("Expansion hook of ‘{}’", element_of(&node).name);
                let diagnostic =
                    FlmDiagnostic::error(ExtCondition::handler_failed(&error, &handler), node.span().clone());
                Ok(CoreExpansion::Emit(xp_facade.xp.recover(cx_facade.cx, node, diagnostic)?))
            }
        }
    }
}

/// The ids of `staged`, each of which this call staged, at most once; the
/// hook's failure otherwise (a node staged by another call, or named twice,
/// would break the tree being built).
fn emitted(staged: &[Staged], minted: &[BuildId]) -> Result<Vec<BuildId>, ExtError> {
    let mut ids: Vec<BuildId> = Vec::with_capacity(staged.len());
    for Staged(id) in staged {
        if !minted.contains(id) {
            return Err(ExtError::Argument {
                method: "expand".to_string(),
                detail: "each node the hook returns must have been created during this same call"
                    .to_string(),
            });
        }
        if ids.contains(id) {
            return Err(ExtError::Argument {
                method: "expand".to_string(),
                detail: "a node may appear only once in what the hook returns".to_string(),
            });
        }
        ids.push(*id);
    }
    Ok(ids)
}

/// The address of a context, which identifies the context lent to a call.
fn address_of(cx: &CoreExpandCx<'_>) -> *const () {
    (cx as *const CoreExpandCx<'_>).cast::<()>()
}

/// Whether `a` and `b` are the same node of the same tree.
fn same_node(a: NodeRef<'_, Flm>, b: NodeRef<'_, Flm>) -> bool {
    std::ptr::eq(a.tree(), b.tree()) && a.id() == b.id()
}

/// A failure of the pass, as the hook sees it.
fn core_error(error: &ExpandError) -> ExtError {
    ExtError::Core { kind: "expand".to_string(), detail: error.to_string(), data: serde_json::Value::Null }
}

/// The condition `condition`, as the hook sees it: [`ExtError::Core`] whose kind is the
/// condition's identifier, with its message and its data.
pub(crate) fn condition_error(condition: &impl DiagnosticInfo) -> ExtError {
    ExtError::Core {
        kind: condition.identifier().to_string(),
        detail: condition.to_string(),
        data: diagnostic_value_to_json(&condition.serializable_data()),
    }
}

/// What was lent to one call: the context (by its address) and the use site.
#[derive(Clone, Copy)]
struct Lent<'n> {
    cx: *const (),
    site: NodeRef<'n, Flm>,
}

impl Lent<'_> {
    /// Checks that `site` is the use site lent to the call.
    fn check_site(&self, method: &str, site: &dyn Node<'_>) -> Result<(), ExtError> {
        if same_node(site.core_node_ref(Token::new()), self.site) {
            Ok(())
        } else {
            Err(ExtError::Argument {
                method: method.to_string(),
                detail: "`site` must be the node this hook call was given".to_string(),
            })
        }
    }

    /// The error of a context that is not the one lent to the call.
    fn other_cx(method: &str) -> ExtError {
        ExtError::Argument {
            method: method.to_string(),
            detail: "`cx` must be the context this hook call was given".to_string(),
        }
    }
}

// --- the context -----------------------------------------------------------------------------

/// The context lent to one call of an expansion hook: `flm-core`'s context of
/// the pass at the use site `site`, the one implementation of [`ExpandCx`].
pub struct ExpandCxFacade<'a, 'x, 'n> {
    cx: &'a mut CoreExpandCx<'x>,
    site: NodeRef<'n, Flm>,
    /// The definition the element was declared from, if a helper declared it.
    definition: Option<&'a UserDefinition>,
    /// The nodes [`stage_chars`](ExpandCx::stage_chars) staged.
    staged: Vec<BuildId>,
    /// The first failure of the pass met while staging.
    failure: Option<ExpandError>,
}

impl ExpandCxFacade<'_, '_, '_> {
    /// Stages one characters node holding `text` at the use site: the calls of
    /// `flm-core`'s recovery (`Expander::recover` of the expand pass), with
    /// owned text in place of the site's own.
    fn stage(&mut self, text: &str) -> Result<BuildId, ExpandError> {
        let span = self.site.span().clone();
        let kind = NodeKind::<Flm>::chars(TextContent::Owned(text.into()));
        let state = Arc::clone(self.site.parsing_state());
        let builder = self.cx.builder();
        let ext = Flm::make_node_ext(&kind, &span, &state, builder.staged_children(&[]))?;
        Ok(builder.add(kind, span, state, Vec::new(), ext, ())?)
    }
}

impl ExpandCxCore for ExpandCxFacade<'_, '_, '_> {
    fn with_core(&mut self, _: Token, f: &mut dyn FnMut(&mut CoreExpandCx<'_>)) {
        f(self.cx);
    }
}

impl ExpandCx for ExpandCxFacade<'_, '_, '_> {
    fn stage_chars(&mut self, text: &str) -> Result<Staged, ExtError> {
        match self.stage(text) {
            Ok(id) => {
                self.staged.push(id);
                Ok(Staged(id))
            }
            Err(error) => {
                let reported = core_error(&error);
                self.failure.get_or_insert(error);
                Err(reported)
            }
        }
    }

    fn definition(&self) -> Option<UserDefinition> {
        self.definition.cloned()
    }
}

// --- the expander ----------------------------------------------------------------------------

/// The expander lent to one call of an expansion hook: `flm-core`'s expander,
/// what was lent to the call, and the extension and the package that
/// registered the hook; the one implementation of [`Expander`].
pub struct ExpanderFacade<'a, 'n> {
    xp: &'a mut dyn CoreExpander,
    lent: Lent<'n>,
    owner: &'a Owner,
    /// The nodes `instantiate` and `recover` staged.
    staged: Vec<BuildId>,
    /// The first failure of the pass met through this façade.
    failure: Option<ExpandError>,
}

impl ExpanderFacade<'_, '_> {
    /// Records the answer of a call on `flm-core`'s expander: the staged
    /// nodes, or the pass's failure.
    fn answered(&mut self, answer: Result<Vec<BuildId>, ExpandError>) -> Result<Vec<Staged>, ExtError> {
        match answer {
            Ok(ids) => {
                self.staged.extend(ids.iter().copied());
                Ok(ids.into_iter().map(Staged).collect())
            }
            Err(error) => {
                let reported = core_error(&error);
                self.failure.get_or_insert(error);
                Err(reported)
            }
        }
    }

    /// The hook's diagnostic as `flm-core`'s, at the use site unless it has a
    /// place of its own.
    fn diagnostic(&self, diagnostic: Diagnostic) -> Result<FlmDiagnostic, ExtError> {
        diagnostic_to_core(diagnostic, self.lent.site.span().clone())
    }
}

impl Sealed for ExpanderFacade<'_, '_> {}

impl DurableOwner for ExpanderFacade<'_, '_> {
    fn durable_table(&self, _: Token) -> Arc<DurableTable> {
        Arc::clone(&self.owner.durable)
    }
}

impl ExpanderCore for ExpanderFacade<'_, '_> {
    fn with_core(&mut self, _: Token, f: &mut dyn FnMut(&mut dyn CoreExpander)) {
        f(self.xp);
    }
}

impl Expander for ExpanderFacade<'_, '_> {
    fn depth(&self) -> usize {
        self.xp.depth()
    }

    fn recursion_limit(&self) -> usize {
        self.xp.recursion_limit()
    }

    fn lang(&self) -> Box<dyn BuiltLang + '_> {
        Box::new(BuiltLangFacade { lang: self.xp.lang(), durable: Arc::clone(&self.owner.durable) })
    }

    fn instantiate(
        &mut self,
        cx: &mut dyn ExpandCx,
        site: &dyn Node<'_>,
        template: &dyn CompiledTemplate,
        bindings: &dyn PlaceholderBindings,
    ) -> Result<Vec<Staged>, ExtError> {
        const METHOD: &str = "instantiate";
        self.lent.check_site(METHOD, site)?;
        let site = self.lent.site;
        let lent_cx = self.lent.cx;
        let xp = &mut *self.xp;
        let mut same_cx = false;
        let mut answer = None;
        cx.with_core(Token::new(), &mut |core_cx| {
            if address_of(core_cx) != lent_cx {
                return;
            }
            same_cx = true;
            template.with_core(Token::new(), &mut |template| {
                bindings.with_core(Token::new(), &mut |bindings| {
                    answer = Some(xp.instantiate(core_cx, site, template, bindings));
                });
            });
        });
        if !same_cx {
            return Err(Lent::other_cx(METHOD));
        }
        // `None` only for the bindings of a definition with no compiled
        // variant for its mode, which `variant_for_use` never answers.
        match answer {
            Some(answer) => self.answered(answer),
            None => Err(ExtError::Argument {
                method: METHOD.to_string(),
                detail: "the bindings must come from a compiled definition".to_string(),
            }),
        }
    }

    fn recover(&mut self, cx: &mut dyn ExpandCx, site: &dyn Node<'_>, diagnostic: Diagnostic) -> Result<Vec<Staged>, ExtError> {
        const METHOD: &str = "recover";
        self.lent.check_site(METHOD, site)?;
        let mut diagnostic = Some(self.diagnostic(diagnostic)?);
        let site = self.lent.site;
        let lent_cx = self.lent.cx;
        let xp = &mut *self.xp;
        let mut answer = None;
        cx.with_core(Token::new(), &mut |core_cx| {
            if address_of(core_cx) != lent_cx {
                return;
            }
            if let Some(diagnostic) = diagnostic.take() {
                answer = Some(xp.recover(core_cx, site, diagnostic));
            }
        });
        match answer {
            Some(answer) => self.answered(answer),
            None => Err(Lent::other_cx(METHOD)),
        }
    }

    fn argument_values<'t>(&mut self, site: &dyn Node<'_>, variant: &dyn ModeVariant) -> Result<ArgumentValues<'t>, ExtError> {
        const METHOD: &str = "argument_values";
        self.lent.check_site(METHOD, site)?;
        let site = self.lent.site;
        let xp = &mut *self.xp;
        let mut answer = None;
        variant.with_core(Token::new(), &mut |variant| {
            answer = Some(xp.argument_values(site, variant).map_err(|error| {
                let unresolvable = error.bad_placeholder().map(|reference| {
                    let definition = variant.template().definition();
                    condition_error(&BadPlaceholder::new(definition, reference, PlaceholderProblem::Unresolvable))
                });
                (error, unresolvable)
            }));
        });
        match answer {
            Some(Ok(values)) => Ok(ArgumentValues::from_core(values)),
            Some(Err((_, Some(unresolvable)))) => Err(unresolvable),
            Some(Err((error, None))) => {
                let reported = core_error(&error);
                self.failure.get_or_insert(error);
                Err(reported)
            }
            // The variant of a definition with no compiled variant for its mode, which
            // `variant_for_use` never answers.
            None => Err(ExtError::Argument {
                method: METHOD.to_string(),
                detail: "the variant must come from a compiled definition".to_string(),
            }),
        }
    }

    fn diagnose(&mut self, diagnostic: Diagnostic) -> Result<(), ExtError> {
        let diagnostic = self.diagnostic(diagnostic)?;
        self.xp.diagnose(diagnostic);
        Ok(())
    }
}

// --- the definition façades ------------------------------------------------------------------

/// The variant of `definition` for `mode`, when the definition is compiled and
/// has one.
fn variant_of(definition: &CoreUserDefinition, mode: Mode) -> Option<Arc<CoreModeVariant>> {
    definition.compiled().and_then(|compiled| compiled.variant(mode).cloned())
}

/// A definition's variant for one mode, the one implementation of
/// [`ModeVariant`]: it owns the definition's `Arc` and the mode, and shares
/// the variant's template and default values.
pub(crate) struct ModeVariantFacade {
    definition: Arc<CoreUserDefinition>,
    mode: Mode,
    /// The variant's template.
    template: Arc<CoreCompiledTemplate>,
    /// The compiled default values, with their argument indices, in
    /// increasing order of index.
    defaults: Vec<(usize, Arc<CoreCompiledTemplate>)>,
}

impl ModeVariantFacade {
    /// The variant `variant` of `definition` for `mode`.
    pub(crate) fn new(definition: Arc<CoreUserDefinition>, mode: Mode, variant: &CoreModeVariant) -> ModeVariantFacade {
        let template = Arc::clone(variant.template());
        let defaults = variant.defaults().map(|(index, value)| (index, Arc::clone(value))).collect();
        ModeVariantFacade { definition, mode, template, defaults }
    }
}

impl ModeVariantCore for ModeVariantFacade {
    fn with_core(&self, _: Token, f: &mut dyn FnMut(&CoreModeVariant)) {
        if let Some(variant) = variant_of(&self.definition, self.mode) {
            f(&variant);
        }
    }

    fn definition_and_mode(&self, _: Token) -> (Arc<CoreUserDefinition>, Mode) {
        (Arc::clone(&self.definition), self.mode)
    }
}

impl ModeVariant for ModeVariantFacade {
    fn template(&self) -> Box<dyn CompiledTemplate> {
        Box::new(CompiledTemplateFacade { template: Arc::clone(&self.template) })
    }

    fn defaults(&self) -> Vec<(usize, Box<dyn CompiledTemplate>)> {
        self.defaults
            .iter()
            .map(|(index, value)| {
                let template: Box<dyn CompiledTemplate> = Box::new(CompiledTemplateFacade { template: Arc::clone(value) });
                (*index, template)
            })
            .collect()
    }
}

/// A template of a definition's variant for one mode, the implementation of
/// [`CompiledTemplate`] beside the durable one: the variant's template or the
/// default value of one argument, shared with the variant.
pub(crate) struct CompiledTemplateFacade {
    template: Arc<CoreCompiledTemplate>,
}

impl CompiledTemplateCore for CompiledTemplateFacade {
    fn with_core(&self, _: Token, f: &mut dyn FnMut(&CoreCompiledTemplate)) {
        f(&self.template);
    }

    fn shared(&self, _: Token) -> Arc<CoreCompiledTemplate> {
        Arc::clone(&self.template)
    }
}

impl CompiledTemplate for CompiledTemplateFacade {
    fn placeholders(&self) -> Vec<PlaceholderRef> {
        placeholder_refs(&self.template)
    }
}

/// The placeholders of `template`, in its tree's storage order, each with the
/// text of its substitution argument and the function it is given to.
pub(crate) fn placeholder_refs(template: &CoreCompiledTemplate) -> Vec<PlaceholderRef> {
    template
        .placeholders()
        .map(|(node, reference)| PlaceholderRef {
            written: reference.written.clone(),
            target: reference.target.clone(),
            path: reference.path.clone(),
            substitution: template.substitution_text(node),
            function: template.function_call(node).map(|call| call.function.name().to_string()),
        })
        .collect()
}

/// The bindings of a use site for a definition's variant, the one
/// implementation of [`PlaceholderBindings`]: it owns a copy of the use site's
/// node, the definition's `Arc` and the mode, and builds `flm-core`'s
/// [`DefinitionBindings`](CoreDefinitionBindings) when asked.
pub(crate) struct DefinitionBindingsFacade<'t> {
    site: Box<dyn Node<'t> + 't>,
    definition: Arc<CoreUserDefinition>,
    mode: Mode,
}

impl<'t> DefinitionBindingsFacade<'t> {
    /// The bindings of `site` for the variant `variant`.
    pub(crate) fn new(site: &dyn Node<'t>, variant: &dyn ModeVariant) -> DefinitionBindingsFacade<'t> {
        let (definition, mode) = variant.definition_and_mode(Token::new());
        DefinitionBindingsFacade { site: site.clone_box(Token::new()), definition, mode }
    }
}

impl PlaceholderBindingsCore for DefinitionBindingsFacade<'_> {
    fn with_core(&self, _: Token, f: &mut dyn FnMut(&dyn CorePlaceholderBindings)) {
        if let Some(variant) = variant_of(&self.definition, self.mode) {
            let bindings = CoreDefinitionBindings::new(self.site.core_node_ref(Token::new()), &variant);
            f(&bindings);
        }
    }

    fn clone_box<'a>(&self, token: Token) -> Box<dyn PlaceholderBindings + 'a>
    where
        Self: 'a,
    {
        Box::new(DefinitionBindingsFacade {
            site: self.site.clone_box(token),
            definition: Arc::clone(&self.definition),
            mode: self.mode,
        })
    }
}

impl PlaceholderBindings for DefinitionBindingsFacade<'_> {}

/// The bindings of [`ExtraValues::over`](crate::api::lang::rewrites::userdefs::ExtraValues::over):
/// `flm-core`'s values, resolved when the bindings were made, and a copy of
/// the base bindings; it lays the values over the base's `flm-core` bindings
/// when asked.
pub(crate) struct LayeredBindingsFacade<'b> {
    values: CoreExtraValues,
    base: Box<dyn PlaceholderBindings + 'b>,
}

impl<'b> LayeredBindingsFacade<'b> {
    /// The bindings of `values` over `base`.
    pub(crate) fn new(values: CoreExtraValues, base: Box<dyn PlaceholderBindings + 'b>) -> LayeredBindingsFacade<'b> {
        LayeredBindingsFacade { values, base }
    }
}

impl PlaceholderBindingsCore for LayeredBindingsFacade<'_> {
    fn with_core(&self, token: Token, f: &mut dyn FnMut(&dyn CorePlaceholderBindings)) {
        let values = &self.values;
        self.base.with_core(token, &mut |base| f(&values.over(base)));
    }

    fn clone_box<'a>(&self, token: Token) -> Box<dyn PlaceholderBindings + 'a>
    where
        Self: 'a,
    {
        Box::new(LayeredBindingsFacade { values: self.values.clone(), base: self.base.clone_box(token) })
    }
}

impl PlaceholderBindings for LayeredBindingsFacade<'_> {}
