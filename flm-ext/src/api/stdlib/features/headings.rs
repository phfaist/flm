//! Mirrors [`flm_core::stdlib::features::headings`]: the heading kinds of the
//! registry, and a heading of a given kind built by a program.
//!
//! A heading of the document that an extension builds is a part of a
//! composed tree: [`heading_node`] gives the part of a heading of a kind of
//! the registry, from the parts of its title and its labels, which the
//! extension places among the parts of the tree it composes with
//! [`copy_pieces_into_value`](crate::api::lang::copy::copy_pieces_into_value),
//! such as the tree of a fragment that an assembly stage adds or the node of
//! a piece. The heading is numbered, listed in a table of contents, referred
//! to and lowered like a heading written with a command. [`heading_kinds`]
//! gives the heading kinds of the registry.
//!
//! Left out: the configuration of the feature and its declarations of heading
//! kinds and commands ([`HeadingsConfig`](flm_core::stdlib::features::headings::HeadingsConfig),
//! [`HeadingDecl`](flm_core::stdlib::features::headings::HeadingDecl)), which a
//! package writes as settings; the service slot of the kinds
//! ([`KINDS_SLOT`](flm_core::stdlib::features::headings::KINDS_SLOT)), whose
//! value is not data ([`heading_kinds`] reads it); the arguments of a heading
//! ([`heading_arguments`](flm_core::stdlib::features::headings::heading_arguments)),
//! which [`heading_node`] gives in place; the headings of the lists of the
//! library ([`ListHeading`](flm_core::stdlib::features::headings::ListHeading));
//! and the other items of the feature (its element, its rules, its stages),
//! which an extension does not declare again.

use flm_core::stdlib::features::headings as core_headings;
use serde_json::Value;

use crate::api::core::registry::FlmRegistry;
use crate::api::lang::copy::{ArgumentPieces, FieldPiece, UnwrittenPiece, ValuePiece, WrittenPiece};
use crate::api::model::aspects::Label;
use crate::runtime::ExtError;
use crate::sealed::Token;

/// Mirrors [`FEATURE`](flm_core::stdlib::features::headings::FEATURE): the
/// feature's registered name, `headings`, which declares the element of a
/// heading ([`heading_node`]). Nothing differs.
pub const FEATURE: &str = core_headings::FEATURE;

/// Mirrors [`HEADING`](flm_core::stdlib::features::headings::HEADING): the
/// name of the element type of all headings, `flm.heading`, of which a heading
/// is a node ([`heading_node`]). Nothing differs.
pub const HEADING: &str = core_headings::HEADING;

/// Mirrors [`BACKMATTER`](flm_core::stdlib::features::headings::BACKMATTER):
/// the heading kind `backmatter`, which has no heading command. No document
/// writes a heading of this kind; a program creates one with
/// [`heading_node`]. Nothing differs.
pub const BACKMATTER: &str = core_headings::BACKMATTER;

/// Mirrors [`EFFECTIVE_SETTINGS`](flm_core::stdlib::features::headings::EFFECTIVE_SETTINGS):
/// the table of the effective settings of the `headings` feature,
/// `flm.headings.effective-settings`. What differs: the name alone; a stage
/// reads the table as its projection, `{ headings: { NAME: { level } } }`
/// ([`HeadingsEffectiveSettings`](flm_core::stdlib::features::headings::HeadingsEffectiveSettings)).
pub const EFFECTIVE_SETTINGS: &str = core_headings::EFFECTIVE_SETTINGS.name();

/// Mirrors [`flm_core::stdlib::features::headings::HeadingKind`]: one heading
/// kind as the `headings` feature gives it to the other features: its name,
/// its level and the label types that a heading of the kind accepts. Nothing
/// differs: it is re-exported. Across a binding `{"name", "level",
/// "label_types"}`.
pub use flm_core::stdlib::features::headings::HeadingKind;

/// Mirrors [`flm_core::stdlib::features::headings::HeadingKinds`]: the heading
/// kinds of the registry, in the order of the configuration of the `headings`
/// feature, which [`heading_kinds`] answers. Nothing differs: it is
/// re-exported. Across a binding `{"kinds": [kind, …]}`, each kind a
/// [`HeadingKind`]; the method `kind` is Rust's alone.
pub use flm_core::stdlib::features::headings::HeadingKinds;

/// Mirrors [`heading_kinds`](flm_core::stdlib::features::headings::heading_kinds):
/// the heading kinds of the registry `registry`, the kinds that have no
/// heading command included; `None` for a registry without the `headings`
/// feature. What differs: the function takes the registry, whose services
/// hold the kinds (the services have no form across the boundary), and
/// answers the kinds as data.
pub fn heading_kinds(registry: &dyn FlmRegistry) -> Option<HeadingKinds> {
    core_headings::heading_kinds(registry.core_registry(Token::new()).services()).cloned()
}

/// Mirrors [`heading_node`](flm_core::stdlib::features::headings::heading_node):
/// the part of a new heading of the heading kind `kind` of the registry
/// `registry`, with the title `title` and the labels `labels`, which an
/// extension places among the parts of a tree it composes (as
/// `ValuePiece::Unwritten`). The star and the key-value options are absent,
/// so the heading is numbered if its kind is numbered and is listed in a
/// table of contents; the trailing argument holds one `\label` field per
/// label, written `type:label`, and is absent when `labels` is empty. A
/// heading of a kind with heading commands is the heading that the command
/// with those arguments writes; for a kind without a command, such as
/// [`BACKMATTER`], the function is the only way for an extension to build a
/// heading node. The labels' types are not checked: a label of a type that
/// the heading kind does not accept is reported where the labels of headings
/// are checked, as for a written heading.
///
/// What differs: the part is data ([`UnwrittenPiece`]), the node of the
/// element [`HEADING`] that the feature [`FEATURE`] declares with the kind's
/// name as its key; the copy that takes it looks the declaration up. The node
/// takes the span and the parsing state of the anchor of that copy (`at` is
/// `None`), which a caller changes by setting the part's field `at`.
///
/// # Errors
///
/// The registry has no `headings` feature, or its configuration has no
/// heading kind named `kind` ([`ExtError::Core`] of kind `heading-node`).
pub fn heading_node<'t>(
    registry: &dyn FlmRegistry,
    kind: &str,
    title: Vec<ValuePiece<'t>>,
    labels: &[Label],
) -> Result<UnwrittenPiece<'t>, ExtError> {
    let core = registry.core_registry(Token::new());
    let fields = |fields: Vec<(&str, String)>| {
        let fields = fields
            .into_iter()
            .map(|(name, text)| FieldPiece {
                name: name.to_string(),
                arguments: vec![Some(vec![WrittenPiece::Text(text)])],
            })
            .collect();
        ArgumentPieces::Fields(fields)
    };
    let arguments = core_headings::heading_arguments(core, kind, ArgumentPieces::Content(title), labels, fields)
        .map_err(|error| ExtError::Core { kind: "heading-node".to_string(), detail: error.to_string(), data: Value::Null })?;
    Ok(UnwrittenPiece {
        owner: FEATURE.to_string(),
        element: HEADING.to_string(),
        key: kind.to_string(),
        at: None,
        arguments,
    })
}
