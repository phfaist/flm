//! Mirrors [`flm_core::stdlib::features::numbering`]: the names of the
//! numbering feature, the declarations a feature contributes to it as data,
//! and the [`Counters`] façade over the table of the points' numbers.
//!
//! A construct numbered by a counter of its own declares the counter
//! ([`CounterDecl`]) and its counter style ([`CounterStyleDecl`]) through
//! [`FeatureBuilder::peer_slot`](crate::api::core::registry::FeatureBuilder::peer_slot)
//! into [`COUNTERS_SLOT`] and [`STYLES_SLOT`], names them in the number source
//! of its reference points, and reads the number of a point back from the
//! table [`COUNTERS`] (a rule declares the read with `reads_opt(COUNTERS)`).
//! The word a `\ref` writes before the number is the style's
//! [`prefix_words`](CounterStyleDecl::prefix_words).
//!
//! What differs from `flm-core`: the table names are `&str` constants; the
//! declarations are `flm-core`'s own types, re-exported, which a binding
//! writes as data (the shapes are those of the service slots' readers,
//! [`FeatureBuilder::peer_slot`](crate::api::core::registry::FeatureBuilder::peer_slot));
//! the table is read through the [`Counters`] façade, whose record is data
//! and whose number segments are the extension API's nodes.
//!
//! The data forms across a JSON binding: a counter declaration `{ name,
//! default_style, docs?, within?, nesting? }`; a counter style `{ name,
//! number_format?, sub_levels?, prefix_words?, delimiters?, join?,
//! name_in_link?, repeat_parents_in_range?, ranges?, number_writer? }`, each
//! field given in its `flm-core` type's serde form (`prefix_words` is `{
//! base: { one, other }, variants? }`, `number_format` is `{ formats: text }`
//! or `{ initial: text }`); a parent set `{ name, counters: [name] }`; a
//! [`Within`] `{ parents: { one: name } | { any: [name] } | { set: name },
//! joiner, no_restart }`; [`FormatOptions`] `{ variant?, with_word?,
//! with_delimiters? }`; a point's identifier `{ addr: { tree, node }, index
//! }`, the address as a lowerer's `addr()` or a stage's walk answers it.
//!
//! Left out, each with the reason:
//!
//! - `Counters::format_in_style`: it takes a compiled `CounterStyle`; no
//!   construct formats a number in a style derived for it.
//! - `Counters::format_with_keys`: not public in `flm-core`.
//! - `Counters::format_many`, `ManyNumbers`, `format_many`: the `\ref`
//!   rule's list form; a construct formats its own number.
//! - `Counters::style`, `lookup`, `points`, `len`, `is_empty`, `insert`,
//!   `number_within`, `number_nested`: the stage's own writing interface,
//!   and readers no construct needs.
//! - `own_number`, `OwnNumber`, `Counters::resolve_own`, `point_written_at`:
//!   the two readers of [`Counters`] make the decision of `own_number`
//!   themselves, with the point's node in its frozen tree; and an
//!   extension's span carries no source, by which `point_written_at` finds a
//!   point.
//! - `OutsideDocument`: the condition that decision reports. In a rule, the
//!   two readers of [`Counters`] report it themselves, once for a point, so
//!   that the rule has nothing to report.
//! - `WithinJoinerDecl`, `NumberWriterDecl` and their traits: each wraps a
//!   trait object, behavior rather than data; their slot names are
//!   mirrored, so that a value given for them meets the slot table's
//!   message.
//! - `NumberingOptions`, `CounterOptions`, `WithinOption`: a document's
//!   options, not a feature's declaration.
//! - `identifier_text`, `CounterValue`, `Ancestor`, `Parent`, `Segment`,
//!   `format`, `parts`, the compiled types and the stage's conditions: the
//!   stage's internals.

use flm_core::model::addr::NodeAddr;
use flm_core::stdlib::features::numbering as core_numbering;

use crate::adapter::tables::PointsCore;
use crate::api::model::aspects::PointId;
use crate::api::techy::node::Tree;
use crate::runtime::ExtError;
use crate::sealed::Sealed;

// --- the names ---------------------------------------------------------------------------------

/// Mirrors [`COUNTERS`](flm_core::stdlib::features::numbering::COUNTERS):
/// the numbering feature's table of the points' numbers, `flm.counters`,
/// read through the [`Counters`] façade. What differs: the name alone.
pub const COUNTERS: &str = core_numbering::COUNTERS.name();

/// Mirrors [`COUNTERS_SLOT`](flm_core::stdlib::features::numbering::COUNTERS_SLOT):
/// the service slot of the counters, `flm.numbering.counters`, which takes a
/// [`CounterDecl`]. Nothing differs.
pub const COUNTERS_SLOT: &str = core_numbering::COUNTERS_SLOT;

/// Mirrors [`STYLES_SLOT`](flm_core::stdlib::features::numbering::STYLES_SLOT):
/// the service slot of the counter styles, `flm.numbering.styles`, which
/// takes a [`CounterStyleDecl`]. Nothing differs.
pub const STYLES_SLOT: &str = core_numbering::STYLES_SLOT;

/// Mirrors [`WITHIN_JOINERS_SLOT`](flm_core::stdlib::features::numbering::WITHIN_JOINERS_SLOT):
/// the service slot of the registered within-joiners,
/// `flm.numbering.within-joiners`. What differs: no value an extension
/// gives as data fills it (a within-joiner is behavior).
pub const WITHIN_JOINERS_SLOT: &str = core_numbering::WITHIN_JOINERS_SLOT;

/// Mirrors [`NUMBER_WRITERS_SLOT`](flm_core::stdlib::features::numbering::NUMBER_WRITERS_SLOT):
/// the service slot of the number writers, `flm.numbering.number-writers`.
/// What differs: no value an extension gives as data fills it (a number
/// writer is behavior).
pub const NUMBER_WRITERS_SLOT: &str = core_numbering::NUMBER_WRITERS_SLOT;

/// Mirrors [`PARENT_SETS_SLOT`](flm_core::stdlib::features::numbering::PARENT_SETS_SLOT):
/// the service slot of the parent sets, `flm.numbering.parent-sets`, which
/// takes a [`ParentSetDecl`]. Nothing differs.
pub const PARENT_SETS_SLOT: &str = core_numbering::PARENT_SETS_SLOT;

// --- the declarations --------------------------------------------------------------------------

/// Mirrors the declarations of [`flm_core::stdlib::features::numbering`]:
/// [`CounterDecl`], [`CounterStyleDecl`], [`ParentSetDecl`], the place of a
/// counter ([`Within`], [`Parents`], [`WithinJoinerSpec`]), the words and
/// delimiters of a style ([`PrefixWords`], [`PluralWords`], [`Delimiters`]),
/// its number template ([`NumberTemplate`]) and the options of a number's
/// formatting ([`FormatOptions`]). Nothing differs: they are `flm-core`'s
/// own, re-exported; their data forms are given in the module's text.
pub use flm_core::stdlib::features::numbering::{
    CounterDecl, CounterStyleDecl, Delimiters, FormatOptions, NumberTemplate, ParentSetDecl, Parents, PluralWords,
    PrefixWords, Within, WithinJoinerSpec,
};

// --- the table ---------------------------------------------------------------------------------

/// Mirrors [`CounterRecord`](flm_core::stdlib::features::numbering::CounterRecord):
/// what the table holds for a numbered point. What differs: it is the
/// record's projection as data, as the table's projection writes it: the
/// counter's name, the value's components (the number, then the
/// sub-numbers), the counter style's name, and the address of the node of
/// the scoped instance the point was counted in, if any. The ancestors are
/// not carried.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterRecord {
    /// The counter the point counts in.
    pub counter: String,
    /// The counter's value at the point: the number, then the sub-numbers.
    pub value: Vec<i64>,
    /// The name of the counter style the point's number is shown in.
    pub style: String,
    /// The node the scoped instance the point was counted in is attached to,
    /// or `None` for the counter's single sequence through the document.
    pub instance: Option<NodeAddr>,
}

/// Mirrors [`NumberSegment`](flm_core::stdlib::features::numbering::NumberSegment):
/// one stretch of a number, its content and the reference point it links
/// to. What differs: the content is the façade of the segment's tree (a
/// synthesized value whose root is a list node over the content's nodes),
/// which a rule places with
/// [`Lowerer::splice`](crate::api::core::lowering::Lowerer::splice); the
/// fields are public.
pub struct NumberSegment {
    /// The segment's content.
    pub content: Box<dyn Tree>,
    /// The reference point the segment links to, or `None`.
    pub link: Option<PointId>,
}

/// Mirrors [`Counters`](flm_core::stdlib::features::numbering::Counters):
/// the table of the points' numbers, as a stage's context or a rule's
/// lowerer answers it for [`COUNTERS`]
/// ([`TableValue::Counters`](crate::api::core::data::table::TableValue::Counters)).
///
/// What differs: the two readers below; the record is data. Across a JSON
/// binding a point is read back from its data form `{ addr: { tree, node },
/// index }`, its address in the frozen tree that it names, a tree of the
/// document or a synthesized value, for a stage and for a rule in every round
/// alike. The trait is sealed: the adapter alone implements it.
///
/// Each reader answers for the point whose number the point's node shows as
/// its own, as `flm-core`'s
/// [`own_number`](flm_core::stdlib::features::numbering::own_number) gives
/// it to a lowering rule, with that node taken from its frozen tree: for a
/// point of a document tree, what the table holds for that
/// point; for a point of a synthesized value, which the table never read,
/// what it holds for the one point of the document written at the place of
/// that point's node, and nothing where no point or more than one is written
/// there. For content copied to be shown again (a heading's title in a table
/// of contents, for instance), each reader thus answers, in a stage and in a
/// rule, with the number of the node the point's node copies, as
/// `flm-core`'s rules show it.
///
/// A numbered point of a value that copies no point of the document (an
/// element of the extension written in the title of the document's metadata,
/// for instance) has no number. In a rule, it is reported as `flm-core`'s
/// rules report it, as the Error
/// [`OutsideDocument`](flm_core::stdlib::features::numbering::OutsideDocument)
/// at the point's node, once for the point when the rule's call ends,
/// whichever reader asked and however often. In a stage, each reader answers
/// nothing for it and nothing is reported: the lowering rule that shows the
/// number reports it. The readers decide this themselves: `own_number`,
/// which makes the decision in `flm-core`, is left out (see the [module
/// documentation](self)).
pub trait Counters: Sealed + PointsCore {
    /// Mirrors [`Counters::record`](flm_core::stdlib::features::numbering::Counters::record):
    /// what the table holds for `point`, or `None` for a point the table
    /// holds no number for (an unnumbered point). What differs: the record
    /// is [`CounterRecord`], its projection; for a point of a synthesized
    /// value, which the table never read, it is the record of the point of
    /// the document written at the place of the point's node (see
    /// [`Counters`]).
    fn record(&self, point: PointId) -> Option<CounterRecord>;

    /// Mirrors [`Counters::format`](flm_core::stdlib::features::numbering::Counters::format):
    /// the number of `point` in the counter style its record holds, as its
    /// segments, or `None` for a point the table holds no number for.
    /// `options` says which variant of the prefix words to use, and whether
    /// the word and the delimiters are written. What differs: the segments
    /// are [`NumberSegment`]s, whose content each shares its tree, and the
    /// result's order is `Result<Option<…>>`; for a point of a synthesized
    /// value, which the table never read, the number is that of the point of
    /// the document written at the place of the point's node, and its
    /// segments link to that point (see [`Counters`]).
    ///
    /// # Errors
    ///
    /// `flm-core`'s `FormatError` ([`ExtError::Core`] of kind `format`).
    fn format(&self, point: PointId, options: &FormatOptions) -> Result<Option<Vec<NumberSegment>>, ExtError>;
}

fn _object_safe(_: &dyn Counters) {}
