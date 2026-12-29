//! This module defines the table of the effective settings of the `headings` feature,
//! `flm.headings.effective-settings` ([`EFFECTIVE_SETTINGS`]), and the stage that writes it.
//!
//! The table contains the level of each heading kind of the registry
//! ([`HeadingsEffectiveSettings`]), and no other setting of the feature. A stage or a
//! [compose template](crate::stdlib::features::compose#the-tables-a-compose-template-reads)
//! that depends on the levels reads them from this table. A feature reads the heading
//! kinds with [`heading_kinds`] when the registry is built.

use techy::serialize::SerialValue;

use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableName};
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::model::names::Name;

use super::heading_kinds;

/// The typed name of the table of the effective settings of the `headings` feature,
/// `flm.headings.effective-settings` ([`HeadingsEffectiveSettings`]). The stage
/// [`EFFECTIVE_SETTINGS_STAGE`] writes this table.
pub const EFFECTIVE_SETTINGS: TableName<HeadingsEffectiveSettings> =
    TableName::new("flm.headings.effective-settings");

/// The name of the stage that writes the table [`EFFECTIVE_SETTINGS`],
/// `flm.headings.write-effective-settings`.
///
/// The stage runs once for the whole document. It reads the heading kinds of the registry
/// with [`heading_kinds`].
pub const EFFECTIVE_SETTINGS_STAGE: &str = "flm.headings.write-effective-settings";

/// The value of the table [`EFFECTIVE_SETTINGS`]: the level of each heading kind of the
/// registry.
///
/// The table contains this setting alone. Its data form ([`Table::project`]) has the
/// form of the setting `headings` of the feature: a map with the key `headings`, whose
/// value is a map from the name of each heading kind to a map with the key `level`. For
/// instance, with the default configuration:
///
/// ```json
/// {
///   "headings": {
///     "section": { "level": 1 },
///     "subsection": { "level": 2 },
///     "subsubsection": { "level": 3 },
///     "paragraph": { "level": 4 },
///     "subparagraph": { "level": 5 },
///     "backmatter": { "level": 1 }
///   }
/// }
/// ```
///
/// - `headings.NAME.level`: The level of the heading kind `NAME`
///   ([`HeadingDecl::level`](super::HeadingDecl::level)).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadingsEffectiveSettings {
    /// The heading kinds, in the order of the configuration
    /// ([`HeadingsConfig::headings`](super::HeadingsConfig::headings)).
    pub headings: Vec<EffectiveHeadingKind>,
}

/// The effective settings of one heading kind in [`HeadingsEffectiveSettings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveHeadingKind {
    /// The name of the heading kind, such as `section`.
    pub name: Name,
    /// The level of the heading kind.
    pub level: u8,
}

impl Table for HeadingsEffectiveSettings {
    /// Replaces the value of the table. The stage writes the table once per run.
    fn absorb(&mut self, piece: HeadingsEffectiveSettings) {
        *self = piece;
    }

    /// `{headings: {NAME: {level}}}`, see [`HeadingsEffectiveSettings`].
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        let headings = self
            .headings
            .iter()
            .map(|kind| {
                let level = SerialValue::Int(i64::from(kind.level));
                (kind.name.to_string(), SerialValue::Map(vec![(String::from("level"), level)]))
            })
            .collect();
        SerialValue::Map(vec![(String::from("headings"), SerialValue::Map(headings))])
    }

    fn piece_class(&self) -> PieceClass {
        PieceClass::DocumentFact
    }
}

impl SingletonTable for HeadingsEffectiveSettings {
    const NAME: &'static str = "flm.headings.effective-settings";
}

/// The stage [`EFFECTIVE_SETTINGS_STAGE`].
pub(super) struct WriteEffectiveSettings;

impl Stage for WriteEffectiveSettings {
    fn decl(&self) -> StageDecl {
        StageDecl::new(EFFECTIVE_SETTINGS_STAGE, Effect::Compute, Scope::Document)
            .writes(EFFECTIVE_SETTINGS)
            .docs(
                "Writes the level of each heading kind of the registry to the table \
                 `flm.headings.effective-settings`.",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        // The feature that registers this stage gives the heading kinds, and the write is
        // declared above, so both are always there.
        if let (Some(kinds), Ok(table)) =
            (heading_kinds(cx.registry().services()), out.table(EFFECTIVE_SETTINGS))
        {
            table.headings = kinds
                .kinds
                .iter()
                .map(|kind| EffectiveHeadingKind { name: kind.name.clone(), level: kind.level })
                .collect();
        }
    }
}
