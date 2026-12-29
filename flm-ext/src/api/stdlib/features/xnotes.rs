//! Mirrors [`flm_core::stdlib::features::xnotes`]: the name of the table of
//! the effective settings of the `xnotes` feature. The module holds names
//! only.
//!
//! Left out: the other items of the feature (its configuration, its xnote
//! kinds, its elements, its rules, its stages and its table of the xnotes).

/// Mirrors [`EFFECTIVE_SETTINGS`](flm_core::stdlib::features::xnotes::EFFECTIVE_SETTINGS):
/// the table of the effective settings of the `xnotes` feature,
/// `flm.xnotes.effective-settings`. What differs: the name alone; a stage
/// reads the table as its projection, `{ kinds: { NAME: { placement } } }`
/// ([`XnotesEffectiveSettings`](flm_core::stdlib::features::xnotes::XnotesEffectiveSettings)).
pub const EFFECTIVE_SETTINGS: &str = flm_core::stdlib::features::xnotes::EFFECTIVE_SETTINGS.name();
