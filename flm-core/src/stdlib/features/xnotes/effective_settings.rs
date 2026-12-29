//! This module defines the table of the effective settings of the `xnotes` feature
//! ([`EFFECTIVE_SETTINGS`]), and the stage that writes it.

use techy::serialize::SerialValue;

use crate::core::data::store::StageOut;
use crate::core::data::table::{PieceClass, ProjectCx, SingletonTable, Table, TableName};
use crate::core::plan::PlanCx;
use crate::core::run::StageCx;
use crate::core::stage::{Effect, Needs, Scope, Stage, StageDecl};
use crate::model::names::Name;

use super::config::{XnoteKind, XnotePlacement};
use super::stages::stage_failed;
use super::KINDS_SLOT;

/// The typed name of the table of the effective settings of the `xnotes` feature,
/// `flm.xnotes.effective-settings` ([`XnotesEffectiveSettings`]). The stage
/// [`EFFECTIVE_SETTINGS_STAGE`] writes this table.
pub const EFFECTIVE_SETTINGS: TableName<XnotesEffectiveSettings> =
    TableName::new("flm.xnotes.effective-settings");

/// The name of the stage that writes the table [`EFFECTIVE_SETTINGS`],
/// `flm.xnotes.write-effective-settings`.
///
/// The stage runs once for the whole document. It reads the xnote kinds of the registry
/// from the service slot [`KINDS_SLOT`].
pub const EFFECTIVE_SETTINGS_STAGE: &str = "flm.xnotes.write-effective-settings";

/// The value of the table [`EFFECTIVE_SETTINGS`]: the placement of each xnote kind of the
/// registry.
///
/// The table contains this setting alone. It also contains the xnote kinds that other
/// features contribute ([`contribute_kind`](super::contribute_kind)), which are not part of
/// the settings of the `xnotes` feature.
///
/// The data form of the table ([`Table::project`]) has the form of the setting `kinds` of
/// the feature: a map with the key `kinds`, whose value is a map from the name of each
/// xnote kind to a map with the key `placement`. For instance, with the default
/// configuration:
///
/// ```json
/// { "kinds": { "footnote": { "placement": "list" } } }
/// ```
///
/// - `kinds.NAME.placement`: Where the xnotes of the kind `NAME` are shown
///   ([`XnoteKind::placement`]), `list` or `in-place`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XnotesEffectiveSettings {
    /// The xnote kinds, in the order of the service slot [`KINDS_SLOT`].
    pub kinds: Vec<EffectiveXnoteKind>,
}

/// The effective settings of one xnote kind in [`XnotesEffectiveSettings`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveXnoteKind {
    /// The name of the xnote kind, such as `footnote`.
    pub name: Name,
    /// Where the xnotes of the kind are shown.
    pub placement: XnotePlacement,
}

impl Table for XnotesEffectiveSettings {
    /// Replaces the value of the table. The stage writes the table once per run.
    fn absorb(&mut self, piece: XnotesEffectiveSettings) {
        *self = piece;
    }

    /// `{kinds: {NAME: {placement}}}`, see [`XnotesEffectiveSettings`].
    fn project(&self, _cx: &dyn ProjectCx) -> SerialValue {
        let kinds = self
            .kinds
            .iter()
            .map(|kind| {
                let placement = SerialValue::Str(kind.placement.as_str().to_string());
                (kind.name.to_string(), SerialValue::Map(vec![("placement".to_string(), placement)]))
            })
            .collect();
        SerialValue::Map(vec![("kinds".to_string(), SerialValue::Map(kinds))])
    }

    fn piece_class(&self) -> PieceClass {
        PieceClass::DocumentFact
    }
}

impl SingletonTable for XnotesEffectiveSettings {
    const NAME: &'static str = "flm.xnotes.effective-settings";
}

/// The stage [`EFFECTIVE_SETTINGS_STAGE`]. It reports [`StageFailed`](super::StageFailed)
/// when it cannot write the table.
pub(super) struct WriteEffectiveSettings;

impl Stage for WriteEffectiveSettings {
    fn decl(&self) -> StageDecl {
        StageDecl::new(EFFECTIVE_SETTINGS_STAGE, Effect::Compute, Scope::Document)
            .writes(EFFECTIVE_SETTINGS)
            .docs(
                "Writes the placement of each xnote kind of the registry to the table \
                 `flm.xnotes.effective-settings`.",
            )
    }

    fn needs(&self, _cx: &PlanCx<'_>) -> Needs {
        Needs::new()
    }

    fn run(&self, cx: &StageCx<'_>, out: &mut StageOut<'_>) {
        let kinds = cx
            .registry()
            .services()
            .services_named::<XnoteKind>(KINDS_SLOT)
            .map(|kind| EffectiveXnoteKind { name: kind.name.clone(), placement: kind.placement })
            .collect();
        match out.table(EFFECTIVE_SETTINGS) {
            Ok(table) => table.kinds = kinds,
            Err(error) => stage_failed(out, EFFECTIVE_SETTINGS_STAGE, error),
        }
    }
}
