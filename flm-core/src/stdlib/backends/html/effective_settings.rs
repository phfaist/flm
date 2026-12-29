//! This module defines the table of the effective settings of the `html` feature,
//! `flm.html.effective-settings` ([`EFFECTIVE_SETTINGS`]), and the stage that writes it.
//!
//! The *effective* value of a setting is the value that the HTML backend uses during the
//! render: the value given in the render request, or the default if the request gives none.
//! A stage or a [compose
//! template](crate::stdlib::features::compose#the-tables-a-compose-template-reads) that
//! depends on such a value reads it from this table.
//!
//! The table contains only the setting `root_heading_level`
//! ([`HtmlEffectiveSettings`]). It does not contain the other settings of the `html`
//! feature.

use techy::serialize::SerialValue;

use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableName};
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::stdlib::backends::pres;

use super::feature::HtmlRenderOptions;
use super::stages::stage_failed;

/// The typed name of the table of the effective settings of the `html` feature,
/// `flm.html.effective-settings` ([`HtmlEffectiveSettings`]). The stage
/// [`EFFECTIVE_SETTINGS_STAGE`] writes this table.
pub const EFFECTIVE_SETTINGS: TableName<HtmlEffectiveSettings> =
    TableName::new("flm.html.effective-settings");

/// The name of the stage that writes the table [`EFFECTIVE_SETTINGS`],
/// `flm.html.write-effective-settings`.
///
/// The stage runs once for the whole document. It reads the render options
/// [`HtmlRenderOptions`], as the emitter of the HTML backend does.
pub const EFFECTIVE_SETTINGS_STAGE: &str = "flm.html.write-effective-settings";

/// The value of the table [`EFFECTIVE_SETTINGS`]: the effective value of the setting
/// `root_heading_level` of the `html` feature.
///
/// The table contains this setting alone. Its data form ([`Table::project`]) is a map with
/// one key, the name of the setting:
///
/// ```json
/// { "root_heading_level": 1 }
/// ```
///
/// - `root_heading_level`: The heading level that the page writes as `<h1>`
///   ([`HtmlRenderOptions::root_heading_level`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlEffectiveSettings {
    /// The effective value of [`HtmlRenderOptions::root_heading_level`].
    pub root_heading_level: u8,
}

impl Default for HtmlEffectiveSettings {
    /// Returns the default value of the setting,
    /// [`DEFAULT_ROOT_HEADING_LEVEL`](pres::DEFAULT_ROOT_HEADING_LEVEL).
    fn default() -> HtmlEffectiveSettings {
        HtmlEffectiveSettings { root_heading_level: pres::DEFAULT_ROOT_HEADING_LEVEL }
    }
}

impl Table for HtmlEffectiveSettings {
    /// Replaces the value of the table. The stage writes the table once per run.
    fn absorb(&mut self, piece: HtmlEffectiveSettings) {
        *self = piece;
    }

    /// `{root_heading_level}`, see [`HtmlEffectiveSettings`].
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        SerialValue::Map(vec![(
            String::from("root_heading_level"),
            SerialValue::Int(i64::from(self.root_heading_level)),
        )])
    }

    fn piece_class(&self) -> PieceClass {
        PieceClass::DocumentFact
    }
}

impl SingletonTable for HtmlEffectiveSettings {
    const NAME: &'static str = "flm.html.effective-settings";
}

/// The stage [`EFFECTIVE_SETTINGS_STAGE`]. It reports
/// [`StageFailed`](super::stages::StageFailed) when it cannot read the options or write the
/// table.
pub(super) struct WriteEffectiveSettings;

impl Stage for WriteEffectiveSettings {
    fn decl(&self) -> StageDecl {
        StageDecl::new(EFFECTIVE_SETTINGS_STAGE, Effect::Compute, Scope::Document)
            .writes(EFFECTIVE_SETTINGS)
            .docs(
                "writes the value of the setting `root_heading_level` in effect for the render \
                 into `flm.html.effective-settings`",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new().option::<HtmlRenderOptions>()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let root_heading_level = match cx.option::<HtmlRenderOptions>() {
            Ok(options) => options.root_heading_level,
            Err(error) => return stage_failed(out, EFFECTIVE_SETTINGS_STAGE, error),
        };
        match out.table(EFFECTIVE_SETTINGS) {
            Ok(table) => *table = HtmlEffectiveSettings { root_heading_level },
            Err(error) => stage_failed(out, EFFECTIVE_SETTINGS_STAGE, error),
        }
    }
}
