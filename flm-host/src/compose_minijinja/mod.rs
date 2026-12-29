//! This module contains the feature `compose-minijinja`, which contributes the template engine
//! `minijinja` and compose templates to the service slots of the library's feature `compose`
//! ([`flm_core::stdlib::features::compose`]).
//!
//! The feature `compose` assembles each output's entry artifact (the HTML page, the
//! printed text, the recomposed LaTeX document) from the output's regions through a
//! **compose template**, a text with named places for those regions, applied by a
//! **template engine**. It declares two service slots, `flm.compose.engines` and
//! `flm.compose.templates` ([`ENGINES_SLOT`], [`TEMPLATES_SLOT`]), and contributes the
//! template engine `content-only` and a compose template `none` for each of the outputs
//! `html`, `text`, `latex-recomposed` and `latex-rendered`
//! ([`compose::none_templates`]).
//!
//! The feature `compose-minijinja` contributes to those two service slots:
//!
//! - the template engine `minijinja` ([`MinijinjaEngine`]), which applies a compose
//!   template written in the template language of the `minijinja` crate;
//! - the compose templates that the host gives to [`ComposeMinijinjaFeature::new`]. The
//!   feature's settings declaration declares the settings of each, as the entry
//!   `template_config.OUTPUT.NAME` of `compose` ([`compose::declare_settings`]).
//!
//! The service slots are `compose`'s, so these are peer contributions
//! ([`FeatureBuilder::peer_slot`]): where `compose` is switched off in the settings, the
//! registry build drops them. A host that uses this feature also registers `compose`.
//!
//! # What a host gives
//!
//! - A reader of qualified paths ([`QualifiedPathReader`](crate::path_reader::QualifiedPathReader)),
//!   through which the engine reads every file that a compose template includes or ships
//!   ([`MinijinjaEngine::new`]).
//! - The compose templates. The module [`templates`] holds the built-in ones, compiled into
//!   the program ([`templates::std_templates`]). A host that has its own compose template of
//!   a built-in name and output leaves the built-in one out of the list. A host that wants
//!   the engine alone, for the compose templates of its other packages, gives an empty list.
//! - With the built-in templates, the files that they read when they are applied: the
//!   host's reader serves the root `std` from [`templates::std_files`].
//!
//! The package `std` of this crate uses the module in this way, with all the built-in
//! templates. The section "The template engine `minijinja` in a host of your own" of the guide
//! chapter "Embedding flm-core", in the documentation of `flm_core`, shows the code of
//! another host.
//!
//! # Cargo features
//!
//! This module is compiled under the cargo feature `compose-minijinja`, and its module
//! [`templates`] under `compose-minijinja-templates`, which turns on `compose-minijinja`. A
//! program that has its own host services turns on one of the two and leaves out the default
//! features of this crate, among them `session`, which compiles the assembly for documents
//! stored in files.
//!
//! # Map of the items
//!
//! - [`ComposeMinijinjaFeature`], [`FEATURE`]: the feature.
//! - [`engine`] ([`MinijinjaEngine`], [`MINIJINJA`]): the template engine.
//! - [`templates`]: the built-in compose templates (cargo feature
//!   `compose-minijinja-templates`).

pub mod engine;
#[cfg(feature = "compose-minijinja-templates")]
pub mod templates;

use std::sync::Arc;

use flm_core::core::registry::{BuildError, FeatureBuilder, FeatureInfo, FlmFeature};
use flm_core::core::settings::{SettingsDecl, SettingsError};
use flm_core::stdlib::features::compose;
use flm_core::stdlib::features::compose::{ENGINES_SLOT, TEMPLATES_SLOT, Template, TemplateEngine};

pub use engine::{MINIJINJA, MinijinjaEngine};

/// The name under which the feature is registered, `compose-minijinja`.
pub const FEATURE: &str = "compose-minijinja";

/// The feature `compose-minijinja`: the template engine `minijinja` and the compose
/// templates that the host gives, contributed through `peer_slot` (the feature `compose`
/// may be switched off). See the [module documentation](self).
pub struct ComposeMinijinjaFeature {
    templates: Vec<Template>,
    settings: SettingsDecl,
    engine: MinijinjaEngine,
}

impl ComposeMinijinjaFeature {
    /// Returns the feature that contributes `templates` to [`TEMPLATES_SLOT`], beside
    /// `engine`, the template engine `minijinja`, with the settings declaration that
    /// declares the settings of `templates` ([`compose::declare_settings`]). `templates` are
    /// the built-in compose templates ([`templates::std_templates`]), other ones, or none.
    ///
    /// # Errors
    ///
    /// The [`SettingsError`] of [`compose::declare_settings`] when the settings of
    /// `templates` cannot be declared.
    pub fn new(templates: Vec<Template>, engine: MinijinjaEngine) -> Result<ComposeMinijinjaFeature, SettingsError> {
        let settings = compose::declare_settings(SettingsDecl::new(FEATURE), &templates)?;
        Ok(ComposeMinijinjaFeature { templates, settings, engine })
    }
}

impl FlmFeature for ComposeMinijinjaFeature {
    fn info(&self) -> FeatureInfo {
        FeatureInfo::new(FEATURE, "Template engine minijinja").docs(
            "the template engine `minijinja` and the compose templates given with it",
        )
    }

    fn settings(&self) -> Option<SettingsDecl> {
        Some(self.settings.clone())
    }

    fn register(&self, b: &mut FeatureBuilder<'_>) -> Result<(), BuildError> {
        // The slots are `compose`'s, which may be switched off.
        b.peer_slot::<dyn TemplateEngine>(ENGINES_SLOT, Arc::new(self.engine.clone()))?;
        for template in &self.templates {
            b.peer_slot::<Template>(TEMPLATES_SLOT, Arc::new(template.clone()))?;
        }
        Ok(())
    }
}
